# Witch's Trial Build and Deployment

## System Requirements

- Operating System: Windows 10/11, Linux (X11/Wayland), or macOS.
- Rust toolchain: 1.85+ (stable channel).
- Graphics: GPU supporting Vulkan 1.2+, DirectX 12, Metal, or OpenGL 3.3+.

## Build and Run Commands

```bash
# Debug build and execute all 88 unit tests
cargo test

# Strict linter verification (zero warnings policy)
cargo clippy --all-targets -- -D warnings

# Build optimized release binary
cargo build --release

# Run optimized release binary (optional developer map override: --map secret.tmx)
cargo run --release
```

The resulting binary will be placed in `target/release/witchs-trial` (or `witchs-trial.exe` on Windows). All `assets/` (TMX maps `demo.tmx` and `secret.tmx` plus `levels.cfg`; dynamic `.tsx` tilesets including `ts_castle`, `ts_castle_extra`, `ts_bricks`, `ts_prototype`, `ts_main`; data-driven `assets/player/witch/*.png` animation strips (`idle`, `walk`, `run`, `crouch`, `jump`, `fall`, `dash`, `slide`, `push`) and `anim.cfg` plus optional `assets/player/beast/` overrides; `assets/npc/ss_cat.png` and `assets/npc/cat_lines.cfg`; optional `assets/ui/note_paper.png`; 2 looping music tracks; and 12 `.wav` SFX files backing 14 `SfxEvent` cues) are embedded directly into the executable via `include_dir`, with `build.rs` (`cargo:rerun-if-changed=assets`) ensuring edits re-trigger embedding on rebuild. The binary runs standalone without requiring an external `assets/` folder next to it (local disk files still take priority if present), and configuration is saved to `settings.cfg` beside the executable.

## Automated GitHub Releases

Automated multi-platform standalone binaries (paired with `LICENSE` and `CREDITS.txt`) are published via GitHub Actions on tag pushes matching `v*`.
Each release includes SHA256 checksums and automatically generated release notes detailing changes between tags.

### Running Release Archives on macOS

The macOS release builds a universal binary (`x86_64` + `arm64`) with executable permissions and ad-hoc `codesign` signature. Because GitHub Release archives are not Apple-notarized, clear the Gatekeeper quarantine attribute and ensure executable permissions after unpacking:

```bash
xattr -dr com.apple.quarantine ./witchs-trial && chmod +x ./witchs-trial
```
