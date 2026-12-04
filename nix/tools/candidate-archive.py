"""Assemble one standalone executable and its project licenses for Nix."""
import gzip
from pathlib import Path
import stat
import sys
import tarfile
import zipfile


def assemble(executable, archive, mit, apache):
    mode = executable.stat().st_mode
    if not stat.S_ISREG(mode) or not mode & stat.S_IXUSR:
        raise ValueError(f"expected an installed executable: {executable}")
    files = [(executable.name, executable, 0o755),
             ("LICENSE-MIT", mit, 0o644), ("LICENSE-APACHE", apache, 0o644)]
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive, "w") as output:
            for name, path, mode in files:
                entry = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
                entry.create_system = 3  # UNIX permission bits
                entry.external_attr = (stat.S_IFREG | mode) << 16
                output.writestr(entry, path.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
    else:
        with archive.open("wb") as raw, gzip.GzipFile(
            filename="", fileobj=raw, mode="wb", mtime=0, compresslevel=9
        ) as compressed, tarfile.open(fileobj=compressed, mode="w|", format=tarfile.USTAR_FORMAT) as output:
            for name, path, mode in files:
                entry = tarfile.TarInfo(name)
                entry.size = path.stat().st_size
                entry.mode = mode
                with path.open("rb") as source:
                    output.addfile(entry, source)


if __name__ == "__main__":
    assemble(*(Path(arg) for arg in sys.argv[1:]))
