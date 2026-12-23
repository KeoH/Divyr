# Divyr

**Divyr** is a 2D game development studio inspired by **DIV Games Studio**, combining a decoupled Python 2D game engine (`pygame-ce`) with a native integrated IDE built in Rust (`divyr-studio`).

- **Engine (`engine/`, package `divyr`):** Standalone Python 3.12+ 2D runtime built around independent coroutine processes (`yield frame()`), hierarchical signals (`S_KILL`, `S_SLEEP`, `S_FREEZE`, `S_WAKEUP` and `*_TREE` variants), Z-ordered cached rendering, pixel-perfect collisions, modern `.dfpg` graphic libraries, 2D parallax scroll/tilemaps, audio, and a non-blocking JSON-RPC 2.0 debug server.
- **IDE (`ide/`, binary `divyr-studio`):** Native Rust IDE with dockable panels, Python code editor, project manager (`divyr.toml`), FPG & control-point editor, pixel-art editor, tilemap editor, audio previewer, runner console, live process inspector, telemetry graphs, and export assistant.

---

## Repository Structure

```text
divyr/
├── engine/         # Python 2D runtime package (`divyr`, managed with uv)
├── ide/            # Rust IDE workspace (`divyr-studio`)
├── packaging/      # Ubuntu `.deb` packaging script (`build-deb.sh`)
├── protocol/       # Shared JSON-RPC 2.0 IPC schema (`schema.json`)
├── examples/       # Playable demo projects (`shmup_demo/`, `platformer_demo/`)
└── docs/           # Technical specification (`SPEC.md`), guides, and roadmap
```

---

## Quickstart

### Prerequisites
- **Python 3.12+** and [`uv`](https://docs.astral.sh/uv/) (for the `divyr` engine)
- **Rust toolchain** (`cargo`, `rustc`) (for `divyr-studio`)

### Running the Engine & Examples

Install the engine dependencies and run a demo project from the CLI:

```bash
# Run the vertical shoot'em up demo
uv run --project engine divyr run examples/shmup_demo

# Run the 2D platformer demo
uv run --project engine divyr run examples/platformer_demo
```

To enable the live debug IPC server (JSON-RPC 2.0 over TCP on `127.0.0.1:19890` by default):

```bash
uv run --project engine divyr run examples/shmup_demo --debug-port 19890
```

### Running `divyr-studio` (IDE)

```bash
cd ide
cargo run --release
```

From `divyr-studio`, open any folder containing a `divyr.toml` (such as `examples/shmup_demo` or `examples/platformer_demo`) and press **Play** to launch the runtime with live console output and IPC debugging.

### Instalación en Ubuntu (`.deb`)

Puedes compilar y generar un paquete `.deb` autocontenido para instalar **Divyr Studio** en el sistema (incluyendo el binario `/usr/bin/divyr-studio`, el lanzador de escritorio con su icono y el motor `divyr` en `/usr/share/divyr-studio/engine`):

```bash
# 1. Compilar y empaquetar el .deb (genera dist/divyr-studio_<version>_<arch>.deb)
./packaging/build-deb.sh

# 2. Instalar el paquete en Ubuntu/Debian
sudo apt install ./dist/divyr-studio_*.deb
```

Una vez instalado, puedes abrir **Divyr Studio** desde el menú de aplicaciones de Ubuntu o ejecutando `divyr-studio` en la terminal. El entorno virtual de `uv` se gestiona automáticamente en `~/.cache/divyr-studio/venv` sin requerir permisos de administrador.

> Para desinstalarlo: `sudo apt remove divyr-studio`.

---

## Documentation & Contracts

- [Guía de Creación de Juegos (`docs/GUIA_CREACION_JUEGOS.md`)](docs/GUIA_CREACION_JUEGOS.md) — Guía práctica paso a paso en español para crear juegos con Divyr y `divyr-studio`.
- [Referencia de la API (`docs/API_REFERENCE.md`)](docs/API_REFERENCE.md) — Referencia concisa de la API pública del paquete Python `divyr`.
- [Análisis de Herramientas de Audio (`docs/ANALISIS_AUDIO_DIVYR.md`)](docs/ANALISIS_AUDIO_DIVYR.md) — Análisis comparativo con Unity3D, evaluación de backends y hoja de ruta de audio para Divyr.
- [Technical Specification (`docs/SPEC.md`)](docs/SPEC.md) — `divyr.toml`, `.dfpg` atlas format, Tilemap JSON format, and IPC transport.
- [IPC Protocol Schema (`protocol/schema.json`)](protocol/schema.json) — JSON Schema (Draft 2020-12) for JSON-RPC 2.0 debug messages.
- [Development Plan (`docs/plan_de_trabajo_divyr_motor_2d_estilo_div_ide_en_rust.md`)](docs/plan_de_trabajo_divyr_motor_2d_estilo_div_ide_en_rust.md) — Full architecture and 6-phase roadmap.
