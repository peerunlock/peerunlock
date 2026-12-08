{
  description = "PeerUnlock Android native library and matching Kotlin bindings";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  inputs.rust-overlay = {
    url = "github:oxalica/rust-overlay";
    inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { self, nixpkgs, rust-overlay, ... }:
    let
      version = (builtins.fromTOML (builtins.readFile ../Cargo.toml)).workspace.package.version;
      archiveInfo = assert version == (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version; {
        inherit version;
        revision = self.rev or (self.dirtyRev or "unknown");
      };
      perSystem = nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-darwin" ];
      packagesFor = system:
        let
          pkgs = import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
            config.allowUnfree = true;
          };
          inherit (pkgs) lib;
          project = lib.fileset.toSource {
            root = ../.;
            fileset = lib.fileset.unions [
              ../Cargo.toml ../crates/client ../crates/core ../crates/protocol
              ./Cargo.toml ./Cargo.lock ./src ../LICENSE-APACHE ../LICENSE-MIT
            ];
          };
          vendor = pkgs.rustPlatform.importCargoLock { lockFile = ./Cargo.lock; };
          rust = pkgs.rust-bin.stable."1.99.1".minimal.override {
            targets = [ "aarch64-linux-android" "x86_64-linux-android" ];
          };
          bindgen = assert pkgs.uniffi-bindgen.version == "0.33.0"; pkgs.uniffi-bindgen;
          host = if pkgs.stdenv.isLinux then "linux-x86_64" else "darwin-x86_64";
          ndk = pkgs.stdenvNoCC.mkDerivation {
            pname = "android-ndk-llvm";
            version = "28.2.13676358";
            src = pkgs.androidenv.androidPkgs.all.packages.ndk.v28_2_13676358;
            nativeBuildInputs = [ pkgs.unzip ] ++ lib.optional pkgs.stdenv.isLinux pkgs.patchelf;
            phases = [ "unpackPhase" "installPhase" ];
            installPhase = ''
              mkdir -p "$out/build"
              mv toolchains meta source.properties NOTICE* "$out/"
              mv build/cmake "$out/build/"
              llvm="$out/toolchains/llvm/prebuilt/${host}"
              patchShebangs "$llvm/bin"
            '' + lib.optionalString pkgs.stdenv.isLinux ''
              # Preserve Google's relative search paths for its bundled host libraries.
              for tool in clang ld.lld llvm-ar llvm-ranlib llvm-strip llvm-readelf; do
                patchelf --set-interpreter "${pkgs.stdenv.cc.bintools.dynamicLinker}" \
                  --add-rpath "${lib.makeLibraryPath [ pkgs.zlib pkgs.stdenv.cc.cc.lib pkgs.glibc ]}" \
                  "$(realpath "$llvm/bin/$tool")"
              done
            '';
          };
          llvm = "${ndk}/toolchains/llvm/prebuilt/${host}/bin";
          cargoConfig = ''
            export CARGO_HOME="$TMPDIR/cargo"
            mkdir -p "$CARGO_HOME"
            cat > "$CARGO_HOME/config.toml" <<'CONFIG'
            [source.crates-io]
            replace-with = "vendored-sources"
            [source.vendored-sources]
            directory = "${vendor}"
            CONFIG
          '';
          library = arch: abi:
            let
              target = "${arch}-linux-android";
              key = lib.replaceStrings [ "-" ] [ "_" ] target;
              clang = "${llvm}/${target}28-clang";
            in pkgs.stdenv.mkDerivation {
              name = "peerunlock-mobile-${abi}";
              src = project;
              nativeBuildInputs = [ rust ];
              "CC_${key}" = clang;
              "CXX_${key}" = "${clang}++";
              "AR_${key}" = "${llvm}/llvm-ar";
              ANDROID_NDK_HOME = ndk;
              "CARGO_TARGET_${lib.toUpper key}_LINKER" = clang;
              buildPhase = cargoConfig + ''
                cd mobile
                cargo build --target ${target} --release --frozen -j "$NIX_BUILD_CORES"
              '';
              installPhase = ''
                mkdir -p "$out"
                cp target/${target}/release/libpeerunlock_mobile.so "$out/"
              '';
              dontFixup = true;
            };
          arm = library "aarch64" "arm64-v8a";
          x86 = library "x86_64" "x86_64";
          sources = builtins.fromJSON (builtins.readFile ../nix/licenses/sources.json)
            // builtins.fromJSON (builtins.readFile ./licenses/sources.json);
          extra = pkgs.linkFarm "peerunlock-mobile-license-inputs" (lib.mapAttrsToList (name: spec: {
            inherit name;
            path = pkgs.fetchurl { inherit name; inherit (spec) url sha256; };
          }) sources);
          licenses = pkgs.runCommand "peerunlock-mobile-LICENSES.txt" {
            nativeBuildInputs = [ rust pkgs.python3 ];
          } (cargoConfig + ''
            cd ${project}/mobile
            for target in aarch64-linux-android x86_64-linux-android; do
              cargo tree --frozen --target "$target" -e normal --prefix none --format '{p}' >> "$TMPDIR/tree"
              cargo tree --frozen --target "$target" -e normal,no-proc-macro --prefix none --format '{p}' >> "$TMPDIR/target-tree"
            done
            python3 -B ${./licenses}/generate.py --catalog ${../nix/licenses} \
              --project ${project} --vendor ${vendor} --std ${pkgs.rustPlatform.rustLibSrc} --extra ${extra} \
              --tree "$TMPDIR/tree" --target-tree "$TMPDIR/target-tree" --output "$out"
          '');
        in {
          arm64-v8a = arm;
          x86_64 = x86;
          default = pkgs.runCommand "peerunlock-mobile-android" {
            nativeBuildInputs = [ rust bindgen pkgs.gnutar pkgs.gzip ];
          } (cargoConfig + ''
            cd ${project}/mobile
            bundle="$TMPDIR/bundle"
            mkdir -p "$bundle"/{jniLibs/{arm64-v8a,x86_64},licenses}
            cp ${arm}/*.so "$bundle/jniLibs/arm64-v8a/"
            cp ${x86}/*.so "$bundle/jniLibs/x86_64/"
            uniffi-bindgen generate ${arm}/libpeerunlock_mobile.so --language kotlin \
              --config ${./bindings.toml} --out-dir "$bundle/kotlin" --no-format --metadata-no-deps
            cp ${licenses} "$bundle/LICENSES.txt"
            cp ${ndk}/NOTICE* "$bundle/licenses/"
            cp ${pkgs.writeText "build.json" (builtins.toJSON archiveInfo)} "$bundle/build.json"
            mkdir -p "$out"
            tar --sort=name --mtime=@1 --owner=0 --group=0 --numeric-owner -C "$bundle" \
              -czf "$out/peerunlock-mobile-android.tar.gz" .
          '');
        };
    in { packages = perSystem packagesFor; };
}
