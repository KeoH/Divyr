# Divyr Technical Specification

Version: `1.3` (Engine & IDE `0.6.0`, Raylib 2D/2.5D/3D backend)

This document defines the canonical file formats and IPC contracts shared between the Python runtime (`engine/`, package `divyr`, powered by Raylib with a CPU headless backend) and the Rust IDE (`ide/`, binary `divyr-studio`).

---

## 1. Project Manifest (`divyr.toml`)

Every Divyr project contains a `divyr.toml` file at its root directory with a `[project]` table and an optional `[render3d]` table for 2.5D/3D projects.

### `[project]` Schema

| Key | Type | Required | Default | Description |
| :--- | :--- | :---: | :--- | :--- |
| `name` | `string` | Yes | — | Project name / identifier. |
| `version` | `string` | No | `"0.1.0"` | Project semantic version. |
| `divyr_version` | `string` | No | `">=0.1.0"` | Compatible `divyr` engine version constraint (use `">=0.6.0"` for VFX/physics/scene loader features). |
| `resolution` | `[int, int]` | No | `[320, 240]` | Logical canvas `[width, height]` in pixels (`width >= 1, height >= 1`). |
| `fps` | `int` | No | `60` | Fixed logic timestep target frames per second (`>= 1`). |
| `entry_point` | `string` | No | `"main.py"` | Relative POSIX path to the main Python entry script. |
| `window_title` | `string` | No | `<name>` | OS window title. |
| `scale` | `int` | No | `2` | Integer window display scale multiplier (`>= 1`). |
| `mode` | `string` | No | `"2d"` | Rendering pipeline mode: `"2d"`, `"2.5d"`, or `"3d"`. |
| `backend` | `string` | No | `"auto"` | Backend selector: `"auto"` (Raylib GPU when windowed, Headless CPU under `--headless`), `"raylib"`, or `"headless"`. |
| `dependencies` | `list[string]` | No | `[]` | Optional PEP 508 PyPI package specs (e.g. `["pymunk>=6.9.0", "rapier3d>=0.30.0", "numpy>=1.26.0"]`) installed automatically via `uv run --with` when running or exporting. A `requirements.txt` in the project root is also detected automatically. |

### `[render3d]` Schema (Optional, for `mode = "2.5d"` or `"3d"`)

| Key | Type | Required | Default | Description |
| :--- | :--- | :---: | :--- | :--- |
| `fov` | `number` | No | `45.0` | Default vertical field of view in degrees for `Camera3D`. |
| `near` | `number` | No | `0.1` | Near clip plane distance. |
| `far` | `number` | No | `1000.0` | Far clip plane distance. |
| `msaa` | `bool` | No | `false` | Enable 4x MSAA hint on the Raylib OpenGL context. |
| `vsync` | `bool` | No | `true` | Enable vertical sync hint on the Raylib window. |
| `ambient_color` | `[int, int, int]` | No | `[90, 95, 110]` | Default RGB ambient light color (`0..255`). |

### Example (`2.5d` / `3d` project)

```toml
[project]
name = "platformer_25d_demo"
version = "0.1.0"
divyr_version = ">=0.6.0"
resolution = [640, 360]
fps = 60
entry_point = "main.py"
window_title = "Skybridge 2.5D — Divyr Demo"
scale = 2
mode = "2.5d"
backend = "auto"
dependencies = []

[render3d]
fov = 52.0
near = 0.1
far = 150.0
ambient_color = [78, 92, 128]
msaa = true
vsync = true
```

---

## 2. Modern FPG Format (`.dfpg`)

A modern FPG graphic library is a directory (conventionally named `<name>.dfpg/`) containing an `atlas.json` manifest and one or more PNG files. Images are loaded into CPU-backed RGBA `Surface`s (Pillow) with precomputed bit-packed `AlphaMask`s for pixel-perfect 2D collisions (including rotated/scaled transforms) and lazily uploaded to Raylib VRAM textures when rendering in GPU mode. `.dfpg` sprites are usable in 2D `Process`es, `.dui` UI images/9-slice panels, and 2.5D/3D `Process3D` billboards (`quad_upright`, `billboard`, `cylindrical`).

### `atlas.json` Schema

| Field | Type | Required | Description |
| :--- | :--- | :---: | :--- |
| `version` | `string` | No | Format version (default `"1.0"`). |
| `name` | `string` | No | Optional human-readable library name (defaults to directory name). |
| `graphs` | `GraphEntry[]` | Yes | List of graphic definitions. |

#### `GraphEntry`

| Field | Type | Required | Description |
| :--- | :--- | :---: | :--- |
| `id` | `int` | Yes | Positive integer (`>= 1`), unique within the FPG. Graph ID `0` is reserved for "no graphic / invisible". |
| `alias` | `string \| null` | No | Optional unique non-empty name for lookup by string. |
| `image` | `string` | Yes | Relative POSIX path to a PNG image inside the FPG directory. |
| `rect` | `[int, int, int, int] \| null` | No | Optional `[x, y, w, h]` sub-rectangle in pixels for spritesheet slicing. |
| `control_points` | `ControlPoint[]` | No | List of `{ "id": int, "x": int, "y": int }` in local graph pixel coordinates (top-left = `(0, 0)`). Point `0` is the pivot (defaults to `(w // 2, h // 2)`). |
| `nine_slice` | `[int, int, int, int] \| null` | No | Optional `[top, right, bottom, left]` inset slice sizes in pixels for 9-slice UI scaling. |
| `normal_map` | `string \| null` | No | Optional relative POSIX path to a normal-map PNG (e.g. `"hero_n.png"`) inside the FPG directory for 2D/2.5D lighting. |

---

## 3. Tilemap JSON Format

Tilemaps are stored as `.json` files (conventionally `*.tilemap.json` or inside `maps/`) and shared between the IDE tilemap editor and the engine's scroll/tilemap loader.

| Field | Type | Required | Default | Description |
| :--- | :--- | :---: | :--- | :--- |
| `version` | `string` | No | `"1.0"` | Format version. |
| `width` | `int` | Yes | — | Map width in tiles (`>= 1`). |
| `height` | `int` | Yes | — | Map height in tiles (`>= 1`). |
| `tile_size` | `int` | Yes | — | Square tile size in pixels (`>= 1`, e.g., `16`, `32`). |
| `fpg` | `string` | Yes | — | Relative POSIX path to the `.dfpg` directory used for tile graphics. |
| `layers` | `Layer[]` | Yes | — | Ordered list of layers (`name`, `parallax_x`, `parallax_y`, `solid`, `tiles: int[][]`) rendered back-to-front. |

---

## 4. Declarative UI Format (`.dui` + `.dcss`)

Divyr UI Toolkit uses strict XML layout documents (`.dui`) paired with CSS-subset stylesheets (`.dcss`), stored conventionally under `assets/ui/`. UI documents render identically on top of 2D, 2.5D, and 3D scenes in either `"logical"` (interleaved by DIV `z`-order; default HUD `z = -500`, modals `z = -1500`) or `"window"` (native OS window HD resolution) coordinate spaces.

- **Widgets:** `<ui>`, `<link>`, `<box>`/`<div>`, `<label>`/`<span>`, `<button>`, `<image>`, `<progress>`, `<input>`, `<slider>`, `<scroll>`.
- **Focus & Spatial Navigation:** `Tab`/`Shift+Tab`, arrow keys, gamepad D-pad/stick, directional `nav-up`/`nav-down`/`nav-left`/`nav-right`.
- **Stylesheet Subset:** `:root` variables, Flexbox layout, `px`/`%`/`vw`/`vh`, `:hover`/`:active`/`:focus`/`:disabled`, `::fill`/`::thumb`, `fpg("atlas", "key")` + 9-slice, CSS `transition`, and `-divyr-antialias` (default `true`).

---

## 5. 3D Assets (`.glb` / `.gltf` / `.obj`), Shaders & Marker Conventions

- **Coordinate System:** 2D `Process` uses `+X` right, `+Y` down, and classic DIV `z`-order (**higher `z` = further back**). 2.5D/3D `Process3D` uses right-handed world coordinates (`+X` right, `+Y` up, `-Z` forward) resolved by the OpenGL Z-buffer (`alpha_cutout.fs` for transparent 2.5D sprites).
- **Standard Asset Folders (auto-bundled on export):** `assets/models/`, `assets/textures/`, `assets/shaders/`, `scenes/`.
- **`.glb` / `.gltf` Marker Conventions (`parse_glb_markers` / `spawn_from_glb`):**
  - `collider_*` / `colision_*` -> auto-registered `StaticCollider3D` (mesh AABB if mesh present, else `AABB.from_center_size(translation, scale)`).
  - `spawn_player`, `spawn_coin_*`, `spawn_enemy_*`, `spawn_goal`, `spawn_light_*` -> exact-name match first, then longest prefix match in `mapping`; glTF `extras` preserved as `marker.extras`.

---

## 6. Declarative 3D / 2.5D Scene Format (`*.scene.json`)

Shared between `divyr.load_scene_3d()` (Python engine) and `Scene3DEditor` (Rust IDE visual 3D composer). Stored conventionally under `scenes/*.scene.json`.

### Top-Level Schema

| Field | Type | Required | Description |
| :--- | :--- | :---: | :--- |
| `version` | `string` | No | Format version (default `"1.0"`). |
| `mode` | `"2.5d" \| "3d"` | No | Scene rendering mode (default `"3d"`). |
| `camera` | `object \| null` | No | `{ position: [x,y,z], target: [x,y,z], up: [x,y,z], fov, projection: "perspective"\|"orthographic", near, far }`. |
| `skybox` | `object \| null` | No | `{ top_color: [r,g,b], bottom_color: [r,g,b], enabled: bool }`. |
| `fog` | `object \| null` | No | `{ enabled: bool, color: [r,g,b], density: number, start: number, end: number }`. |
| `post_effects` | `string[]` | No | Ordered list of post-processing preset names (e.g. `["vignette", "bloom"]`). |
| `lights` | `SceneLight[]` | No | `{ name, kind: "ambient"\|"directional"\|"point"\|"spot", position, direction, color, intensity, enabled, cast_shadows, shadow_bias }`. |
| `entities` | `SceneEntity[]` | No | List of placed scene objects (models, 2.5D billboards, static colliders, or spawn markers). |

#### `SceneEntity`

| Field | Type | Description |
| :--- | :--- | :--- |
| `name` | `string` | Unique human-readable entity identifier. |
| `kind` | `"model" \| "billboard" \| "collider" \| "spawn"` | Entity role in the scene loader & visual viewport. |
| `process_class` | `string \| null` | Optional key looked up in `registry` when `load_scene_3d(path, registry=...)` spawns gameplay processes. |
| `model` | `string \| null` | Relative path to `.glb`/`.gltf`/`.obj` for `"model"` entities. |
| `fpg` / `graph` / `sprite_mode` / `blob_shadow` | `string \| null` / `bool` | 2.5D sprite configuration for `"billboard"` entities (`sprite_mode`: `"quad_upright" \| "billboard" \| "cylindrical"`). |
| `position` / `rotation` / `scale` | `[x, y, z]` | 3D transform (rotation in degrees `[rx, ry, rz]`). |
| `color` | `[r, g, b, a]` | RGBA tint (`0..255`, default `[255, 255, 255, 255]`). |
| `collider` | `object \| null` | `{ kind: "box"\|"sphere"\|"capsule", size?: [w,h,d], radius?: number, height?: number }`. |
| `extras` | `object` | Arbitrary user JSON metadata forwarded to spawned processes. |

---

## 7. VFX Presets, 2D Lighting & Optional Rigid-Body Physics

- **Built-in Post-Processing Presets (`engine/divyr/assets/shaders/`):**
  - `"bloom"` (`bloom.fs`), `"crt"` (`crt.fs`), `"vignette"` (`vignette.fs`), `"chromatic_aberration"` (`chromatic_aberration.fs`), `"cel_shading"` (`cel_shading.fs`), `"dof"` (`dof.fs`), plus per-process `"hit_flash"` (`hit_flash.fs`), `"palette_swap"` (`palette_swap.fs`), and 2D lightmap (`lightmap_2d.fs`).
  - Rendered via ping-pong `RenderTexture2D` chain in `RaylibBackend` and tracked in `HeadlessBackend`.
- **Optional Rigid-Body Physics (`divyr[physics]`):**
  - 2D: `pymunk` (Chipmunk2D) via `Process.enable_physics(...)`.
  - 3D: `rapier3d` (+ `numpy`) via `Process3D.enable_physics_3d(...)`.
  - Lazy-imported so projects that only use arcade/kinematic collisions pay zero import or export overhead.

---

## 8. Debug IPC Protocol (JSON-RPC 2.0, v1.3)

Full formal JSON Schema: [`protocol/schema.json`](../protocol/schema.json).

### Transport & CLI Activation
- **Protocol:** JSON-RPC 2.0 over TCP (`1.3`, backwards-compatible with `1.0`, `1.1`, `1.2`).
- **Host / Port:** `127.0.0.1:19890` (newline-delimited UTF-8 JSON; enabled via `--debug-port <port>` or `DIVYR_DEBUG_PORT=<port>`).

### Methods Summary (18 methods)

| Method | Params | Result |
| :--- | :--- | :--- |
| `ping` | `{}` | `{ pong: true, engine_version, protocol_version: "1.0" \| "1.1" \| "1.2" \| "1.3", pid, mode?, backend? }` |
| `pause` | `{}` | `{ paused: true, frame_number }` |
| `resume` | `{}` | `{ paused: false, frame_number }` |
| `step_frame` | `{ count?: int }` (default `1`) | `{ paused: true, frame_number, steps_executed }` |
| `get_process_tree` | `{}` | `{ frame_number, paused, processes: ProcessSummary[] }` (`z` is `number`; optional `space`, `rot`, `scale3d`, `model`, `billboard`, `visible`) |
| `get_process_detail` | `{ process_id: int }` | `ProcessDetail` (`ProcessSummary` + `frame_percent`, `children_ids`, `locals`) |
| `send_signal` | `{ process_id: int, signal: SignalType }` | `{ ok: true, affected_ids: int[] }` |
| `get_telemetry` | `{}` | `{ fps, frame_time_ms, logic_ms, render_ms, ui_ms, process_count, ui_node_count, paused, frame_number, draw_calls?, triangles?, physics_ms? }` |
| `get_ui_tree` | `{ doc_id?: string \| null }` | `{ frame_number, documents: UiDocumentSummary[] }` |
| `get_ui_node_detail` | `{ doc_id: string, node_id: string }` | `UiNodeDetail` (`rect`, `text`, `attrs`, `inline_style`, `computed_style`, `box_model`, `bindings`, `value?`, `scroll_offset?`) |
| `reload_ui` | `{ path?: string \| null }` | `{ ok: bool, reloaded: string[], errors: UiErrorEntry[] }` |
| `set_ui_inline_style` | `{ doc_id: string, node_id: string, properties: { [k]: string } }` | `{ ok: true, rect: [x, y, w, h] }` |
| `highlight_ui_node` | `{ doc_id?: string \| null, node_id?: string \| null }` | `{ ok: true }` |
| `get_scene_3d` | `{}` | `{ active_camera, lights, fog, debug_draw, models_loaded, shaders_loaded, post_effects?, lights_2d_count?, physics_2d_bodies?, physics_3d_bodies? }` |
| `set_debug_draw_3d` | `{ wireframe?, colliders?, grid?, axes?, raycasts? }` | `{ ok: true, debug_draw: DebugDraw3DState }` |
| `reload_shader` | `{ path?: string \| null }` | `{ ok: bool, reloaded: string[], errors: string[] }` |
| `set_process_transform` | `{ process_id: int, x?, y?, z?, rx?, ry?, rz?, scale?, scale3d?, angle?, size?, visible? }` | `{ ok: true, process: ProcessSummary }` |
| `set_post_effects` | `{ effects: string[] }` | `{ ok: true, post_effects: string[] }` |

### Custom Error Codes
- `-32001`: Process not found · `-32002`: Invalid signal · `-32003`: Invalid engine state · `-32004`: `UI_DOCUMENT_NOT_FOUND` · `-32005`: `UI_NODE_NOT_FOUND`.
