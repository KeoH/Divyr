# Divyr

**2D, 2.5D, and 3D Game Engine & Native Studio inspired by DIV Games Studio** — powered by **Python 3.12+ / Raylib (`pyray`)** and a native **Rust (`egui` / `egui_glow` / `egui_dock`)** IDE.

Divyr brings back the expressive clarity of classic **DIV Games Studio** — independent coroutine processes (`yield frame()`), hierarchical process signals, modern `.dfpg` graphic libraries with control points, and classic Z-ordered rendering — inside a decoupled modern architecture built for fast iteration, live debugging, and standalone game export.

![Divyr Studio Workspace](docs-site/public/screenshots/ide-workspace-overview.png)

---

## Screenshot Gallery

| 3D / 2.5D Scene Composer (`egui_glow`) | GLB / OBJ Model & Marker Inspector |
| :---: | :---: |
| ![3D Scene Editor](docs-site/public/screenshots/ide-scene-3d-editor.png) | ![Model Previewer](docs-site/public/screenshots/ide-model-preview.png) |

| Visual `.dui` / `.dcss` UI Builder | FPG Sprite & Control Points Editor |
| :---: | :---: |
| ![Visual UI Builder](docs-site/public/screenshots/ide-ui-builder.png) | ![FPG Editor](docs-site/public/screenshots/ide-fpg-editor.png) |

| Integrated Pixel Art Editor | Multi-Layer Parallax Tilemap Editor |
| :---: | :---: |
| ![Pixel Art Editor](docs-site/public/screenshots/ide-pixel-art-editor.png) | ![Tilemap Editor](docs-site/public/screenshots/ide-tilemap-editor.png) |

| Retro SFX Synthesizer (`sfxr`-style) | Live JSON-RPC v1.3 Debugger & Telemetry |
| :---: | :---: |
| ![SFX Synthesizer](docs-site/public/screenshots/ide-sfx-synth.png) | ![Live Debugger Inspector](docs-site/public/screenshots/ide-debugger-inspector.png) |

---

## Features

### Python 2D / 2.5D / 3D Engine (`engine/`, package `divyr`)
- **Independent Coroutine Processes & Signals**: Write gameplay actors as `Process` (2D) or `Process3D` (2.5D/3D) coroutines driven by `yield frame()`, with hierarchical signals (`S_KILL`, `S_SLEEP`, `S_FREEZE`, `S_WAKEUP` and `*_TREE` variants).
- **Unified Raylib GPU & Headless CPU Backends**: Hardware-accelerated 2D/2.5D/3D rendering via **Raylib (`pyray`)**, paired with a 100% CPU `HeadlessBackend` for automated tests and CI without a display server.
- **Modern `.dfpg` Graphic Libraries & Scroll/Tilemaps**: Manage `atlas.json` + PNG sprites with normal maps and named control points (`get_point(n)`), upright 2.5D billboards, and multi-layer parallax `Scroll` / `Tilemap` worlds.
- **3D Scenes & Assets**: Load declarative `*.scene.json` scenes and `.glb`/`.obj` models with `spawn_from_glb()`, plus `Camera3D`, `Light3D`, `FogConfig`, `Skybox`, and `CollisionSystem3D` (`raycast`).
- **Shaders, Dynamic Lighting & Game Feel**: Built-in GLSL post-processing shaders (`bloom`, `crt`, `vignette`, `cel_shading`, `dof`, `chromatic_aberration`, `hit_flash`, `palette_swap`), dynamic `Light2D`, `ParticleEmitter`, `tween`, `hit_stop`, and `camera_shake`.
- **Declarative UI Toolkit (`.dui` + `.dcss`)**: Build HUDs, menus, sliders, inputs, and scrollable views using XML templates and Flexbox stylesheets with live hot-reload across 2D, 2.5D, and 3D modes.
- **Optional Physics Backends**: Plug in **Pymunk** for 2D rigid-body physics and **Rapier3D** for 3D physics (`uv sync --extra physics`).
- **Audio & Live Debug IPC**: Adaptive multi-stem music (`play_music_stems`), SFX playback, and a non-blocking TCP JSON-RPC 2.0 debug server (`127.0.0.1:19890`, protocol v1.3).

### Native Rust IDE (`ide/`, binary `divyr-studio`)
- **Dockable Dark Workspace**: Fast native studio built with `egui`, `egui_glow`, and `egui_dock`, with a project manager (`divyr.toml`) and built-in 2D, 2.5D, and 3D starter templates.
- **Code & Shader Authoring**: Python and GLSL editor with syntax highlighting, autocompletion, LSP integration, and a runner console with clickable Python tracebacks.
- **Integrated Asset & Level Editors**: Hardware-accelerated 3D/2.5D Scene Composer, `.glb`/`.obj` model & marker inspector, FPG sprite/control-point editor, pixel-art editor, multi-layer tilemap editor, 3-panel Visual UI Builder, audio previewer, and `sfxr`-style retro SFX synthesizer.
- **Live IPC v1.3 Debugger & Exporter**: Inspect the process tree, edit transforms live, toggle post-processing shaders, browse the UI tree and 3D scene hierarchy, view telemetry graphs, and export standalone games via PyInstaller / Nuitka (including `.deb` output on Linux).

---

## Playable Demos (`examples/`)

| Demo | Mode | Description | Run Command |
| :--- | :---: | :--- | :--- |
| `shmup_demo` | `2D` | Vertical shoot'em up (*Star Vanguard*) | `make run-shmup` |
| `platformer_demo` | `2D` | 2D tilemap platformer with smooth camera (*Pixel Quest*) | `make run-platformer` |
| `ui_demo` | `2D` | Declarative `.dui` / `.dcss` HUD and HD overlay showcase | `make run-ui` |
| `platformer_25d_demo` | `2.5D` | 3D `.glb` stage with upright `.dfpg` sprites and blob shadows (*Skybridge 2.5D*) | `make run-platformer-25d` |
| `dungeon_3d_demo` | `3D` | 3D arena with `.glb` geometry, lights, fog, and VFX (*Obsidian Crypt 3D*) | `make run-dungeon-3d` |
| `lumen_crypt_demo` | `2D` | 2D dynamic lighting dungeon crawler (*Lumen Crypt*) | `make run-lumen-crypt` |
| `styx_arena_demo` | `2D` | Isometric roguelite combat arena (*Styx Arena*) | `make run-project PROJECT=examples/styx_arena_demo` |

Any demo can also be run directly via the CLI, optionally with the live debug server enabled:

```bash
uv run --project engine divyr run examples/shmup_demo
uv run --project engine divyr run examples/shmup_demo --debug-port 19890
```

---

## Repository Structure

```text
divyr/
├── engine/                     # Python 3.12+ 2D/2.5D/3D runtime package (`divyr`, managed with uv)
├── ide/                        # Native Rust IDE crate (`divyr-studio`, egui/eframe/egui_dock)
├── protocol/                   # Shared JSON-RPC 2.0 IPC schema (`schema.json`)
├── examples/                   # 7 playable demo projects (`shmup_demo/`, `platformer_demo/`, ...)
├── packaging/                  # Linux packaging scripts (`build-deb.sh`, `build-appimage.sh`)
├── docs-site/                  # Astro Starlight documentation website
├── docs/                       # Technical specs, API reference, guides, and architecture notes
├── .github/                    # GitHub Actions CI, Release workflow, composite action & coverage script
├── Makefile                    # Unified dev, run, test, smoke, build, and packaging targets
├── release-please-config.json  # Automated SemVer release configuration
└── AGENTS.md                   # Repository conventions and verification checklist
```

---

## Getting Started

### Prerequisites
- **Python 3.12+** and [`uv`](https://docs.astral.sh/uv/) (for the `divyr` engine)
- **Rust toolchain** (`cargo`, `rustc`) (for `divyr-studio`)
- **Node.js 22+** and `npm` *(optional, only for building or serving `docs-site/`)*

### Common Commands

```bash
# Sync Python engine dependencies
make sync

# Run Divyr Studio IDE (release or debug)
make run
make run-ide-debug

# Run any project or attach the live IPC debug server (127.0.0.1:19890)
make run-project PROJECT=examples/platformer_25d_demo
make run-debug PROJECT=examples/shmup_demo DEBUG_PORT=19890

# Serve the Astro Starlight documentation site locally
make docs
```

### Testing & Verification

```bash
# Run Python engine tests (headless) and Rust IDE tests
make test

# Run headless smoke tests on all 7 playable demos (120 frames each)
make smoke

# Full verification (tests, IDE debug build, headless smoke tests)
make check

# Build the static documentation site (docs-site/dist/)
make build-docs
```

---

## Linux Packaging & Installation (`.deb` & `.AppImage`)

Divyr Studio ships self-contained Linux packages that bundle both `/usr/bin/divyr-studio` and the Python `divyr` runtime (`usr/share/divyr-studio/engine/`), automatically managing the `uv` virtual environment in `~/.cache/divyr-studio/venv` with no root permissions required.

```bash
# Build Ubuntu/Debian .deb package -> dist/divyr-studio_<version>_<arch>.deb
make deb

# Build portable Linux .AppImage (requires appimagetool on PATH)
make appimage

# Build both .deb and .AppImage packages
make package
```

To install or remove the `.deb` package on Ubuntu/Debian:

```bash
sudo apt install ./dist/divyr-studio_*.deb
sudo apt remove divyr-studio
```

The AppImage launcher sets `DIVYR_ENGINE_DIR` automatically, and `divyr-studio` resolves the engine directory in order: `DIVYR_ENGINE_DIR` → local workspace `engine/` → executable-relative `../share/divyr-studio/engine` → `/usr/share/divyr-studio/engine`.

---

## CI & Automated Releases

- **CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml))**: Runs on pull requests, `workflow_dispatch`, and calls from `release.yml`:
  - **Engine**: `uv sync --frozen`, `pytest` with line/branch coverage (`coverage.json` + HTML), and 120-frame headless smoke tests across all 7 demos.
  - **IDE**: Zero-warning check (`RUSTFLAGS="-D warnings" cargo check --tests`) and `cargo llvm-cov` coverage reports.
  - **Docs**: `npm ci && npm run build` for `docs-site/`.
  - **Coverage report**: Publishes a combined Python/Rust coverage summary table in the job summary and as a sticky PR comment.
- **Release ([`.github/workflows/release.yml`](.github/workflows/release.yml))**: On every push to `main`, runs `ci.yml`, updates the `release-please` PR (keeping `ide/Cargo.toml`, `ide/Cargo.lock`, `engine/pyproject.toml`, `engine/uv.lock`, `engine/divyr/runtime.py`, and `engine/divyr/ipc.py` in sync), and upon release builds Linux `.deb` and `.AppImage` packages on `ubuntu-22.04` together with `SHA256SUMS.txt`.

---

## Documentation & Contracts

- [Documentation Site (`docs-site/`)](docs-site/) — Astro Starlight site with guides, tutorials, screenshots, and API references (in Spanish).
- [Game Creation Guide (`docs/GUIA_CREACION_JUEGOS.md`)](docs/GUIA_CREACION_JUEGOS.md) — Step-by-step guide to creating games with Divyr and `divyr-studio` (in Spanish).
- [API Reference (`docs/API_REFERENCE.md`)](docs/API_REFERENCE.md) — Concise reference for the public `divyr` Python API (in Spanish).
- [Technical Specification (`docs/SPEC.md`)](docs/SPEC.md) — `divyr.toml`, `.dfpg` atlas format, Tilemap JSON format, and IPC transport.
- [IPC Protocol Schema (`protocol/schema.json`)](protocol/schema.json) — JSON Schema (Draft 2020-12) for JSON-RPC 2.0 debug messages.
- [Audio Analysis (`docs/ANALISIS_AUDIO_DIVYR.md`)](docs/ANALISIS_AUDIO_DIVYR.md) — Audio architecture comparison, backend evaluation, and roadmap (in Spanish).
- [Repository Guide (`AGENTS.md`)](AGENTS.md) — Architecture invariants, SemVer rules, and pre-completion checklist.
