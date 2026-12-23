# Referencia de la API de Divyr (`divyr` v0.10.0)

Referencia concisa de la API pública expuesta por `engine/divyr/__init__.py` (motor 2D, 2.5D y 3D impulsado por **Raylib** con backend CPU *headless* para tests/CI, VFX/post-procesado, iluminación 2D/3D, físicas opcionales `pymunk`/`rapier3d` y escenas declarativas `*.scene.json`).

---

## 1. Primitivas Independientes del Backend

- **`Surface((width, height), color=(0, 0, 0, 0))`**: Superficie RGBA en CPU respaldada por Pillow (sin dependencias de OpenGL ni ventana gráfica).
  - Métodos: `Surface.from_file(path)`, `width`, `height`, `get_size()`, `get_at((x, y))`, `set_at((x, y), rgba)`, `fill(color, rect=None)`, `draw_rect(color, rect, width=0, border_radius=0)`, `subsurface(rect)`, `copy()`, `save(path)`.
- **`Rect(x, y, width, height)`**: Rectángulo entero (`left`, `top`, `right`, `bottom`, `size`, `topleft`, `centerx`, `centery`, `colliderect(other)`, `clip(other)`, `copy()`).
- **`AlphaMask`**: Máscara de bits empaquetada por filas en CPU (`AlphaMask.from_surface(surface, threshold=127)`, `.overlap(other, (ox, oy))`) para colisiones 2D *pixel-perfect* (incluyendo sprites rotados y escalados).
- **`SoundHandle`**: Manejador de audio devuelto por `load_sound()`.

---

## 2. Núcleo de Procesos 2D y Señales

### `Process`
Clase base para todos los procesos estilo DIV. Las subclases implementan `main(self)` como un generador que cede control con `yield frame()`.

- **Atributos principales:** `id`, `x`, `y`, `z` (mayor = más atrás, menor = más delante), `graph` (`int | str | None`), `fpg` (`Fpg | int | None`), `size` (`100.0` = 100%), `angle` (grados, antihorario), `alpha` (`0..255`), `flags` (`FLAG_NONE`, `FLAG_FLIP_H`, `FLAG_FLIP_V`, `FLAG_FLIP_HV`), `priority` (mayor se ejecuta primero), `region` (`0` = pantalla completa), `scroll_id` (`int | None`).
- **Jerarquía:** `father`, `son`, `bigbro`, `smallbro`, `children`, `state` (`ProcessState`: `ALIVE`, `SLEEPING`, `FROZEN`, `DEAD`).
- **Métodos principales:**
  - `get_point(point_id: int) -> tuple[float, float]`
  - `advance(distance: float, angle: float | None = None) -> None`
  - `collision(target: type[Process] | Process | None = None) -> Process | None`
  - `send_signal(sig: Signal | str) -> int`
- **VFX y Game Feel (en `Process` y `Process3D`):**
  - `self.flash(frames: int = 6, color: tuple[int, int, int] = (255, 255, 255)) -> None`: Destello de impacto autodecrementado por fotograma.
  - `self.palette_swap(mapping: dict[tuple[int, int, int], tuple[int, int, int]] | None) -> None`: Intercambio de paleta por proceso.
  - `self.spawn_afterimage(*, lifetime=0.22, color=(140, 200, 255), alpha=160) -> Afterimage | None`: Crea una silueta fantasmal que se desvanece (ideal para *dashes*).
  - `self.play_anim(clip_or_name, *, restart=False, speed=1.0, on_event=None) -> list[str]` / `self.step_anim(dt=None) -> list[str]`: Reproducción de clips de animación del FPG con eventos por fotograma.
  - `yield from self.tween(attr: str, end_value: float, duration_frames: int, *, ease: str = "ease_out_quad")`: Corrutina de interpolación suave integrable directamente en `main()`.
- **Físicas 2D opcionales (`pymunk`, extra `divyr[physics]`):**
  - `self.enable_physics(*, body_type="dynamic" | "kinematic" | "static", shape="box" | "circle", mass=1.0, friction=0.7, elasticity=0.1, size=None, radius=None)`
  - `self.apply_impulse(ix: float, iy: float) -> None`
  - `self.set_velocity(vx: float, vy: float) -> None`

### `frame(percentage: float = 100.0)` y `signal(target, sig)`
- `yield frame(100)` (1 paso/frame), `yield frame(200)` (cada 2 frames), `yield frame(50)` (2 pasos/frame).
- **Señales `Signal`:** `S_KILL`, `S_SLEEP`, `S_FREEZE`, `S_WAKEUP`, `S_KILL_TREE`, `S_SLEEP_TREE`, `S_FREEZE_TREE`, `S_WAKEUP_TREE`.
- **Flags:** `FLAG_NONE = 0`, `FLAG_FLIP_H = 1`, `FLAG_FLIP_V = 2`, `FLAG_FLIP_HV = 3`.

---

## 3. Procesos 3D y 2.5D (`Process3D`)

### `Process3D(Process)`
Subclase de `Process` en espacio 3D de mano derecha (`+X` derecha, `+Y` arriba, `-Z` delante) sobre el mismo `Scheduler`, jerarquías y señales que el 2D.

- **Atributos espaciales:** `x`, `y`, `z` (`float`), `rx`, `ry`, `rz` (alias `pitch`, `yaw`, `roll` en grados), `scale` (`float | tuple[float, float, float]`), `scale_x`, `scale_y`, `scale_z`, propiedad `position -> Vec3`.
- **Renderizado 3D:** `model: Model | str | None`, `mesh: Mesh | None`, `color` / `tint: (r, g, b[, a])`, `shader: Shader | None`, `cast_shadow: bool = True`, `visible: bool = True`, `alpha: int = 255`.
- **Renderizado 2.5D (Sprites `.dfpg` en mundo 3D):** `fpg`, `graph`, `flags`, `sprite_mode: None | "quad_upright" | "billboard" | "cylindrical"` (con *alpha-cutout* automático en el Z-buffer), `pixels_per_unit: float = 16.0`, `blob_shadow: bool = False`, `blob_shadow_radius: float = 0.45`.
- **Colisiones 3D:** `collider: BoxCollider | SphereCollider | CapsuleCollider | None`, `collision_layer: int = 1`, `collision_mask: int = 0xFFFFFFFF`.
- **Métodos 3D:**
  - `advance_3d(distance, *, yaw=None, pitch=None)`, `forward_vector() -> Vec3`, `world_aabb() -> AABB | None`, `collision_3d(target=None) -> Process3D | None`, `ground_y(max_distance=20.0) -> float | None`.
- **Físicas 3D opcionales (`rapier3d`, extra `divyr[physics]`):**
  - `self.enable_physics_3d(*, body_type="dynamic" | "kinematic" | "static", shape="box" | "sphere" | "capsule", mass=1.0, friction=0.7, restitution=0.1, size=None, radius=None, height=None)`
  - `self.apply_impulse_3d(ix: float, iy: float, iz: float) -> None`
  - `self.set_velocity_3d(vx: float, vy: float, vz: float) -> None`

---

## 4. VFX, Post-Procesado y Game Feel (`divyr.vfx`)

### Post-Procesado de Pantalla Completa (`PostProcessStack`)
- `add_effect(name: str, **params)`: Activa un shader *preset* en la cadena ping-pong `RenderTexture2D`.
  - Presets incluidos: `"bloom"`, `"crt"`, `"vignette"`, `"chromatic_aberration"`, `"cel_shading"`, `"dof"`.
  - Ejemplo: `add_effect("vignette", intensity=0.45)`, `add_effect("bloom", intensity=0.6, threshold=0.65)`.
- `remove_effect(name: str) -> bool` / `clear_effects() -> None` / `get_effects() -> list[str]`.

### Emisor de Partículas (`ParticleEmitter`), Hit-Stop, Camera Shake y Tweens
- **`ParticleEmitter(x=0, y=0, z=0, *, mode="2d" | "3d", max_particles=128, speed=(1.0, 3.0), spread=360.0, angle=90.0, gravity=0.0, drag=0.98, lifetime=(0.35, 0.8), size_start=4.0, size_end=1.0, color_start=(255, 230, 120), color_end=(255, 80, 30), alpha_start=255, alpha_end=0, auto_register=True)`**:
  - Pool de objetos ligero que evita crear cientos de corrutinas Python.
  - Métodos/propiedades: `.emit(count=8, *, x=None, y=None, z=None)`, `.active_count`, `.clear()`.
- **`TrailRenderer(*, mode="2d" | "3d", max_points=32, lifetime=0.25, width_start=10.0, width_end=1.0, color_start=(180, 220, 255), color_end=(80, 120, 255), alpha_start=220, alpha_end=0, min_distance=2.0, emitting=True, auto_register=True)`**:
  - Estelas de movimiento para cortes de espada, proyectiles y *dashes*. Soporta `.attach(process, offset=...)`, `.detach()`, `.add_point(x, y, z=0.0)`, `.clear()`.
- **`Afterimage` / `spawn_afterimage(proc, *, lifetime=0.22, color=(140, 200, 255), alpha=160)`**: Siluetas fantasmales que se desvanecen automáticamente.
- **`TelegraphDecal` / `add_telegraph(shape="circle" | "cone" | "line" | "rect", x=0, y=0, z=0, *, mode="2d" | "3d", radius=48.0, length=120.0, width=24.0, angle=0.0, arc_deg=60.0, duration=0.8, color=(255, 65, 65))`**:
  - Indicadores proyectados en el suelo con relleno progresivo `0.0 -> 1.0` para telegrafiar ataques enemigos y áreas de hechizos.
- **`hit_stop(frames: int) -> None`**: Congela la lógica de procesos y la física durante `frames` fotogramas manteniendo renderizado, *camera shake*, partículas y UI activos.
- **`camera_shake(intensity: float, duration_frames: int, decay: float = 0.9) -> None`**: Sacudida amortiguada global (también disponible en `Camera.shake(...)` y `Camera3D.shake(...)`).
- **`tween(target, attr, end_value, duration_frames, *, ease="ease_out_quad")`**: Generador de interpolación usable con `yield from`.
  - Curvas `EASING_FUNCTIONS`: `"linear"`, `"ease_in_quad"`, `"ease_out_quad"`, `"ease_in_out_quad"`, `"ease_in_cubic"`, `"ease_out_cubic"`, `"ease_out_back"`, `"ease_out_bounce"`.

---

## 5. Iluminación 2D (`divyr.lighting2d`) y Escena 3D (`divyr.scene3d`)

### Iluminación 2D (Lightmap GPU `RenderTexture2D`)
- **`Light2D(x, y, radius=120.0, color=(255, 255, 200), intensity=1.0, enabled=True, name=None)`** / **`Lighting2D`**.
- `add_light_2d(x, y, radius=120.0, color=(255, 255, 200), intensity=1.0, *, name=None) -> Light2D | None`
- `clear_lights_2d() -> None`
- `set_ambient_2d(color=(40, 40, 60)) -> None`
- **`SpriteEntry.normal_map: Surface | None`**: Soporte opcional de mapas normales (`"normal_map": "sprite_n.png"` en `atlas.json`).

### Escena 3D, Cámaras, Luces, Niebla y Skybox
- **`Camera3D(position=(0, 4, 10), target=(0, 0, 0), up=(0, 1, 0), *, fov=45.0, projection="perspective" | "orthographic", near=0.1, far=1000.0)`**:
  - `.follow(target, offset=(0, 4, 10), look_offset=(0, 1, 0), smoothing=0.15, *, lock_z=None, bind=True)`, `.unfollow()`, `.orbit(target, yaw_deg, pitch_deg, distance, *, look_offset=(0, 0, 0))`, `.fps_look(origin, yaw_deg, pitch_deg)`, `.shake(intensity, duration_frames, decay=0.9)`.
- **`Light3D(kind="directional" | "ambient" | "point" | "spot", position=(0, 10, 0), direction=(-0.4, -1, -0.3), color=(255, 255, 255), intensity=1.0, enabled=True, name=None, range=25.0, cast_shadows=False, shadow_bias=0.005)`**
- **`FogConfig(enabled=True, color=(20, 24, 36), density=0.02, start=15.0, end=80.0)`**
- **`Skybox(top_color=(24, 34, 64), bottom_color=(92, 148, 212), texture_path=None, enabled=True)`**
- Helpers globales: `set_camera_3d`, `get_camera_3d`, `add_light`, `clear_lights`, `set_fog`, `set_skybox`, `set_debug_draw_3d(wireframe=..., colliders=..., grid=..., axes=..., raycasts=...)`.

---

## 6. Físicas Opcionales (`divyr.physics`)

Instalables con `divyr[physics]` (`pymunk` para 2D, `rapier3d` + `numpy` para 3D). Sincronizadas automáticamente en cada paso de `Runtime.step_once()` (reportando `physics_ms` en telemetría IPC) y liberadas automáticamente al morir el proceso (`DEAD` / `S_KILL`).

- **2D (`pymunk`):** `PhysicsWorld2D`, `Process.enable_physics(...)`, `Process.apply_impulse(ix, iy)`, `Process.set_velocity(vx, vy)`, `set_physics_gravity_2d(gx: float, gy: float)`.
- **3D (`rapier3d`):** `PhysicsWorld3D`, `Process3D.enable_physics_3d(...)`, `Process3D.apply_impulse_3d(ix, iy, iz)`, `Process3D.set_velocity_3d(vx, vy, vz)`, `set_physics_gravity_3d(gx: float, gy: float, gz: float)`.

---

## 7. Modelos 3D, Escenas `*.scene.json`, Shaders y `.glb`

- **`load_scene_3d(path, registry=None, *, apply_to_runtime=True) -> LoadedScene3D`**: Carga una escena declarativa `*.scene.json` creada en el `Scene3DEditor` de Divyr Studio, aplicando cámara, skybox, niebla, efectos de post-procesado, luces, colisionadores estáticos y procesos instanciados a través de `registry`.
  - `LoadedScene3D` expone: `.camera`, `.skybox`, `.fog`, `.post_effects`, `.lights`, `.entities`, `.colliders`, `.spawned_by_name`.
- **`load_model(path) -> Model`** / **`load_shader(vs_path=None, fs_path=None, *, name=None) -> Shader`** / **`reload_shaders(path=None) -> dict`** / **`reset_model_registry()`**.
- **Primitivas procedimentales:** `create_cube_mesh`/`model`, `create_plane_mesh`/`model`, `create_sphere_mesh`/`model`, `create_cylinder_mesh`/`model`.
- **`GlbMarker`**, **`parse_glb_markers(path)`**, **`spawn_from_glb(path, mapping=None, *, create_colliders=True, collider_prefixes=("collider_", "colision_"))`**.

---

## 8. Matemáticas 3D y Colisiones 2D/3D

- **`divyr.math3d`**: `Vec2`, `Vec3`, `AABB`, `Ray`, `forward_from_euler`, `right_from_yaw`, `up_from_euler`.
- **2D (`collision`):** *Spatial hash* + `AlphaMask` en CPU con soporte de rotación, escala y espejado.
- **3D (`CollisionSystem3D`):** `BoxCollider`, `SphereCollider`, `CapsuleCollider`, `StaticCollider3D`, `RaycastHit`, `collision_3d`, `raycast`, `ground_height_below`, `add_static_collider`, `clear_static_colliders`.

---

## 9. Gráficos FPG (`.dfpg`), Scroll 2D, Entrada, Audio, Texto y UI

- **FPG y Animaciones:** `load_fpg`, `create_fpg`, `resolve_fpg`, `reset_fpg_registry`, `Fpg.add_surface(...)` (soporta `control_points`, `nine_slice` y `normal_map`), `Fpg.add_animation(name, frames, *, fps=12.0, loop=True, events={})` (también cargable desde `"animations"` en `atlas.json`), `AnimationClip`, `AnimationController`.
- **Scroll & Tilemaps:** `Tilemap.load(...)`, `start_scroll`, `stop_scroll`, `get_scroll`, `define_region`, `set_clear_color`.
- **Entrada:** `key`, `key_pressed`, `key_released`, `mouse_pos`, `mouse_delta`, `lock_cursor`, `mouse_buttons`, `mouse_pressed`, `ui_wants_mouse`, `ui_wants_keyboard`, `gamepad_axis`, `gamepad_button`.
- **Audio y Música Adaptativa:** `load_sound() -> SoundHandle | None`, `play_sound(snd, volume=1.0, pan=0.0, loops=0, *, pitch=1.0, position_3d=None, max_distance=30.0)`, `play_music`, `stop_music`, `play_music_stems(stems, *, volumes=None, loops=-1)`, `set_stem_volume(name, volume, *, fade_seconds=0.0)`, `set_music_mix(mix, *, fade_seconds=0.5)`, `get_stem_volume(name)`, `stop_music_stems()`.
- **Texto:** `write`, `update_text`, `delete_text`, `delete_all_texts`.
- **UI Declarativo (`.dui` + `.dcss`):** `load_ui`, `unload_ui`, `UIProcess`, `UIDocument`, `UIElement`, `UIEvent`.

---

## 10. Runtime, Configuración, CLI e IPC v1.3

- `run(setup=None, *, width=None, height=None, fps=None, scale=None, title=None, smooth_scale=False, headless=None, debug_port=None, max_frames=None, clear_color=(15, 17, 26), mode=None, backend=None) -> Runtime`
- `get_runtime() -> Runtime | None` / `exit_game() -> None` / `load_project_config(path="divyr.toml") -> ProjectConfig`
- **CLI:** `divyr run <project_dir_or_script> [--debug-port [PORT]] [--headless] [--backend {auto,raylib,headless}] [--max-frames N]`
- **IPC Debug v1.3 (`DEFAULT_DEBUG_HOST = "127.0.0.1"`, `DEFAULT_DEBUG_PORT = 19890`):** Incluye edición de transformaciones en vivo (`set_process_transform`), control en vivo de post-procesado (`set_post_effects`), métricas extendidas en `get_scene_3d` (`post_effects`, `lights_2d_count`, `physics_2d_bodies`, `physics_3d_bodies`) y `physics_ms` en `get_telemetry` (ver [`protocol/schema.json`](../protocol/schema.json)).
