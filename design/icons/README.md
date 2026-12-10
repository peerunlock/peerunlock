# PeerUnlock visual identity

Approved direction: **R1 + T1 + C2 + L2** (December 2026).

The mark combines two equal peer nodes, a rounded rectangular network path, and a compact key. The right branch reaches the key geometrically but fades to zero opacity at its top edge. The color logo is intentionally dimensional; flat and monochrome versions are functional alternatives, not replacements for the primary mark.

## Assets

| File (SVG and PNG unless noted) | Use |
| --- | --- |
| `logo-mark` | Primary gradient mark, transparent, 1024 × 1024 PNG |
| `logo-mark-flat` | Two solid brand colors, transparent, 1024 × 1024 |
| `logo-mark-mono-black`, `logo-mark-mono-white` | Single-color marks, transparent, 1024 × 1024 |
| `logo-horizontal-on-dark`, `logo-horizontal-on-light` | Primary logo and wordmark, transparent, 2400 × 517 |
| `logo-horizontal-mono-black`, `logo-horizontal-mono-white` | Single-color horizontal lockups |
| `wordmark-on-dark`, `wordmark-on-light`, `wordmark-mono-black`, `wordmark-mono-white` | Standalone outlined typography, transparent, 2400 × 397 |
| `github-avatar` | Square plum gradient tile, 1024 × 1024; suitable for organization and repository avatar |
| `favicon` | Transparent vector and 512 × 512 PNG master |
| `web/favicon-*.png`, `web/favicon.ico` | Browser favicon exports; PNG sizes 16, 24, 32, 48, 64, 96, 128, 192, 256; ICO includes 16, 32, 48, 64, 128, 256 |
| `android/adaptive-foreground` | Transparent gradient foreground, 108 × 108 dp canvas, 1024 px PNG master |
| `android/adaptive-background` | Full-bleed plum gradient, 108 × 108 dp canvas, 1024 px PNG master |
| `android/adaptive-monochrome` | Solid white alpha silhouette for system recoloring, 108 × 108 dp canvas, 1024 px PNG master |
| `android/launcher-round`, `android/launcher-rounded` | Flattened circular and rounded-square legacy icons, 1024 px masters |
| `android/themed-preview` | Illustrative themed rendering, not a runtime resource |
| `android/res/` | Ready-to-copy density-qualified bitmaps and adaptive icon XML |
| `preview.png` | Reference board, not a production asset |

All production SVGs are standalone vector geometry (paths, circles, gradients and, for legacy masks, clipping paths). There are no embedded images or runtime font dependencies. PNGs are rendered directly from their masters. Use the SVGs as source of truth.

## Color palette

| Role | Color |
| --- | --- |
| Node highlight | `#DC69FA` |
| Node midtone | `#A735F1` |
| Violet | `#8020EC` |
| Deep violet | `#6215CE` |
| Key orange | `#FF7C16` |
| Key gold | `#FFD02D` |
| Plum launcher top | `#312048` |
| Midnight launcher bottom | `#130C20` |
| Light wordmark Peer | `#F7F4FC` |
| Dark wordmark Peer | `#21182E` |
| Unlock on dark | `#FFAD25` |
| Unlock on light | `#B94D00` |
| Flat purple / orange | `#8020EC` / `#FF9425` |

Exact gradient stops and geometry are specified by `logo-mark.svg`. In particular the right connector uses the same violet (`#7020E3`) at its final two gradient stops, with opacity changing from 1 to 0. It fades across the final 14% of the gradient's 86-unit vertical range (12.04 units). Do not replace this with a gradient to black, white, orange or any other background color.

## Typography and usage

- Wordmark: **PeerUnlock** (capital P and U), Inter Display Semibold, outlined from the actual typeface, tracking −14 font units (2048 units/em). The approved wordmark colors differ by surface, while the primary mark does not.
- Prefer the horizontal lockup for headers, README branding and documentation. Use the mark alone for tight spaces, favicons and avatars.
- Maintain clear space of at least one node radius (26 units in the master) from the visible mark or lockup to unrelated elements. Transparent artboard padding contributes to this space; add layout padding as needed.
- Prefer 24 px or larger for the mark in a UI; 16 px is supported for favicon use but loses fine gradient detail. Prefer a horizontal lockup at 180 px width or larger.
- Use the gradient primary on neutral light or dark surfaces. Use the flat or single-color artwork when reproduction cannot preserve gradients or transparency. Do not stretch, rotate, add outlines, recolor, or introduce a third node.
- All flat and monochrome mark treatments, including both horizontal monochrome lockups and the Android themed icon, use the same 6-unit hard gap instead of the alpha fade (2.04 dp in the Android adaptive layer). This preserves the open-network idea while keeping the branch visually close to the key. Standalone wordmarks contain no mark and are unaffected.
- The SVGs use outlined Inter lettering; no font binaries are distributed. Inter is available under the SIL Open Font License 1.1 at https://rsms.me/inter/.

## Android integration

Copy the contents of `android/res/` into the corresponding `app/src/main/res/` (or the app module's actual resource directory) in `peerunlock-android`. Review existing icon resources before copying; remove conflicting same-name resources in a given qualifier, such as old XML, PNG or WebP launchers. The color foreground and monochrome artwork are separate from the background; do not copy the pre-masked preview in place of the adaptive foreground.

The supplied Android resources use `ic_launcher` and `ic_launcher_round`. Match the manifest's existing resource names or use:

```xml
<application
    android:icon="@mipmap/ic_launcher"
    android:roundIcon="@mipmap/ic_launcher_round"
    ... />
```

- API 26+: adaptive background and foreground XML under `mipmap-anydpi-v26`.
- API 33+: dedicated monochrome layer under `mipmap-anydpi-v33`. Requires a build SDK supporting the monochrome adaptive-icon element; launcher theming depends on device/launcher support.
- Older Android: flattened launcher PNGs under `mipmap-mdpi` through `mipmap-xxxhdpi` (48, 72, 96, 144, 192 px).
- Adaptive bitmaps use corresponding 108, 162, 216, 324, 432 px density-qualified `drawable-*` resources. Bitmap layers are deliberate: they preserve the exact off-center radial gradients and opacity fade from the SVG without relying on Android VectorDrawable conversion approximations.
- All adaptive layers occupy the full 108 dp canvas; the mark is approximately 51.7 × 52.4 dp, centered, and lies inside the 66 dp safe circle. The launcher, not the asset, selects the mask. The opaque background covers the full canvas.
- No device-specific outer shadow, border or pre-applied circular mask on the adaptive layers. The circular/rounded preview and legacy icon SVGs are intentionally masked.
- Reference: https://developer.android.com/develop/ui/compose/system/icon_design_adaptive

## Verification and integration status

The primary mark is byte-identical to the approved `r1-alpha-fade.svg` concept master. Node radii: 26 units each. SVG XML parsed successfully; no embedded raster or text elements; PNG decoding checked. The right branch alpha was sampled at several positions and confirmed to decrease monotonically near the end. The rendered adaptive foreground and monochrome alpha bounds were checked against the centered 66 dp safe circle (maximum nontrivial-alpha radius 32.41 dp). Android XML is well-formed. No actual Android build, emulator or launcher installation was performed; check real launcher masks, themed icon recoloring and resource compilation during integration. No repository has been modified.
