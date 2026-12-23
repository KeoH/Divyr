# AGENTS.md — Divyr Monorepo Guide

**Divyr** is a 2D game development studio inspired by **DIV Games Studio**:
- **Engine (`engine/`, Python 3.12+ / `pygame-ce`, managed with `uv`)**: Standalone 2D runtime (`divyr`) based on independent coroutine processes (`yield frame()`), hierarchical signals, `.dfpg` graphic libraries, pixel-perfect collisions, 2D parallax scroll/tilemaps, audio, dynamic text, and a non-blocking JSON-RPC 2.0 debug server.
- **IDE (`ide/`, Rust / `egui` + `eframe` + `egui_dock`)**: Native desktop studio (`divyr-studio`) with project manager, Python code editor, FPG/control-point editor, pixel-art editor, tilemap editor, audio previewer, retro SFX synthesizer (`sfxr`-style), runner console with clickable tracebacks, live IPC debugger/inspector, and PyInstaller/Nuitka export wizard.

---

## Repository Map

```text
divyr/
├── engine/         # Python runtime package `divyr` (pyproject.toml, divyr/, tests/)
├── ide/            # Rust IDE crate `divyr-studio` (Cargo.toml, assets/, src/)
├── protocol/       # Shared JSON-RPC 2.0 IPC schema (`schema.json`)
├── examples/       # Playable demos (`shmup_demo/`, `platformer_demo/`, `ui_demo/`, `generate_assets.py`)
├── packaging/      # Ubuntu `.deb` build script (`build-deb.sh` -> `dist/*.deb`)
├── docs-site/      # Astro Starlight documentation website (`npm run dev`, `npm run build`)
└── docs/           # `SPEC.md`, `API_REFERENCE.md`, `GUIA_CREACION_JUEGOS.md`, `ANALISIS_AUDIO_DIVYR.md`
```

---

## Development, Test & Packaging Commands

### Python Engine (`engine/`)
```bash
# Sync dependencies
cd engine && uv sync

# Run full headless test suite
cd engine && SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy uv run pytest -v

# Smoke-test an example game headless via CLI
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy uv run --project engine divyr run examples/shmup_demo --headless --max-frames 120
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy uv run --project engine divyr run examples/platformer_demo --headless --max-frames 120
```

### Rust IDE (`ide/`)
```bash
cd ide && cargo test
cd ide && cargo build
cd ide && cargo run
```

### Astro Documentation Site (`docs-site/`)
```bash
cd docs-site && npm run dev
cd docs-site && npm run build
```

### Ubuntu `.deb` Packaging
```bash
# Builds release binary + bundles engine, icons, and .desktop into dist/divyr-studio_<version>_<arch>.deb
./packaging/build-deb.sh
```

### Regenerating Example Assets (Sprites & Retro WAV SFX)
```bash
python3 examples/generate_assets.py
```

---

## Critical Contracts & Invariants

1. **Shared Contracts (`docs/SPEC.md` & `protocol/schema.json`)**:
   - Single source of truth for `divyr.toml`, `.dfpg`/`atlas.json`, `*.tilemap.json`, and the newline-delimited TCP JSON-RPC 2.0 debug protocol (default `127.0.0.1:19890`, `--debug-port`).
   - Any change to IPC methods/payloads MUST stay synchronized across `protocol/schema.json`, `engine/divyr/ipc.py`, and `ide/src/ipc.rs`.
2. **Classic DIV Rendering & Performance**:
   - **Z-order convention**: Higher `z` is drawn **further back**; lower `z` is drawn **in front** (e.g. background `z=100`, player `z=0`, HUD `z=-100`).
   - **Transform LRU cache**: Never run uncached `pygame.transform.rotozoom` per frame; keep transforms indexed by `(fpg_id, graph_id, rounded_angle, size, flags)` in `engine/divyr/renderer.py`.
   - **Default text legibility**: Keep `antialias=True` and readable default font sizing in `engine/divyr/text.py`.
3. **Frozen Bundle Resource Resolution (`engine/divyr/paths.py`)**:
   - All asset/config loaders (`runtime.py`, `fpg.py`, `scroll.py`, `audio.py`, `text.py`) MUST resolve relative paths via `resolve_resource_path()` (checking CWD, caller base, `sys._MEIPASS`, frozen executable dir, and script dir) so PyInstaller/Nuitka standalone exports work when executed from any directory.
4. **System-Installed Engine Support (`/usr/share/divyr-studio/engine`)**:
   - `ide/src/app.rs` falls back to `/usr/share/divyr-studio/engine` when no local workspace `engine/` exists.
   - `ide/src/runner.rs` and `ide/src/export.rs` MUST set `UV_PROJECT_ENVIRONMENT=<cache_dir>/divyr-studio/venv` whenever the engine directory is read-only so `uv run` works without root permissions.
5. **Pure-Rust Native Dialogs (`ide/src/dialogs.rs`)**:
   - Use `rfd` (`xdg-portal`) + `zenity`/`kdialog` CLI fallback. Do **not** introduce GTK C system dependencies into `ide/Cargo.toml`.
6. **IDE Theme & Build Hygiene**:
   - Preserve the dark modern palette and rounded pill styling in `ide/src/theme.rs` (`#0D1017` base, `#131722` panels, `#6366F1` indigo accent).
   - Maintain **0 compiler warnings** in `cargo build` and `cargo test`.
   - Never commit generated build outputs (`dist/`, `*.deb`, `target/`, `.venv/`).
7. **Mandatory Version Bump (SemVer)**:
   - **Every** new feature or bugfix MUST bump the monorepo version following Semantic Versioning:
     - **New feature**: bump **MINOR** (and reset PATCH to `0`, e.g., `0.1.0` -> `0.2.0`).
     - **Bugfix**: bump **PATCH** (e.g., `0.2.0` -> `0.2.1`).
     - **Breaking change** (post-1.0): bump **MAJOR**.
   - Keep ALL version declarations strictly synchronized across:
     - `engine/pyproject.toml` (`version`)
     - `engine/divyr/runtime.py` (`ENGINE_VERSION`, re-exported as `divyr.__version__` in `engine/divyr/__init__.py`)
     - `engine/divyr/ipc.py` (`DebugIpcServer.__init__` default `engine_version`)
     - `ide/Cargo.toml` (`[package].version` + `ide/Cargo.lock` — automatically propagated to the IDE badge via `env!("CARGO_PKG_VERSION")` and to `packaging/build-deb.sh`)

---

## Pre-Completion Verification Checklist

- [ ] **Version bump**: SemVer version incremented (MINOR for features, PATCH for fixes) and synced across `engine/pyproject.toml`, `engine/divyr/runtime.py`, `engine/divyr/ipc.py`, and `ide/Cargo.toml` (+ `ide/Cargo.lock`).
- [ ] **Engine changes**: `SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy uv run --project engine pytest -v` passes.
- [ ] **IDE changes**: `cargo test` passes and `cargo build` succeeds with **0 warnings**.
- [ ] **Packaging / IDE binary changes**: `./packaging/build-deb.sh` succeeds and `dpkg-deb --info dist/divyr-studio_*.deb` is valid.
- [ ] **Example / Engine API changes**: All demos (`examples/shmup_demo`, `examples/platformer_demo`, `examples/ui_demo`) run 120 frames headless with zero exceptions.
- [ ] **Schema / Public API changes**: `docs/SPEC.md`, `protocol/schema.json`, and `docs/API_REFERENCE.md` are updated to match.
