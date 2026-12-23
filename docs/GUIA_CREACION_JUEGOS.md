# Guía de Creación de Juegos en Divyr

Bienvenido a **Divyr** (`v0.6.0`), un entorno de desarrollo de videojuegos **2D, 2.5D y 3D** inspirado en el clásico **DIV Games Studio**, con un motor moderno en **Python (Raylib)** y un IDE nativo en **Rust (`divyr-studio`)**.

En esta guía aprenderás paso a paso cómo estructurar un proyecto, programar con procesos independientes y `yield frame()`, gestionar gráficos `.dfpg`, tilemaps, scroll 2D, UI declarativa `.dui`/`.dcss`, escenas 2.5D y 3D (`*.scene.json` + `.glb`), VFX/shaders/iluminación 2D-3D, físicas opcionales (`pymunk`/`rapier3d`) y depuración en vivo desde `divyr-studio`.

---

## 1. Estructura de un Proyecto y `divyr.toml`

Un proyecto de Divyr es una carpeta que contiene un manifiesto `divyr.toml`, tu script principal (`main.py`) y tus recursos (`.dfpg`, modelos `.glb`/`.obj`, shaders GLSL, UI `.dui`/`.dcss`, tilemaps JSON, audio):

```text
mi_juego/
├── divyr.toml              # Manifiesto y configuración del proyecto
├── main.py                 # Script de entrada
└── assets/
    ├── sprites.dfpg/       # Librería gráfica moderna (atlas.json + PNGs)
    ├── models/             # Modelos y niveles 3D (.glb / .gltf / .obj)
    ├── shaders/            # Shaders GLSL opcionales (.vs / .fs)
    ├── ui/                 # Interfaces declarativas (.dui + .dcss)
    ├── level1.tilemap.json # Nivel de tilemap 2D (opcional)
    └── sfx/                # Sonidos .wav / música .ogg (opcional)
```

### Configuración de `divyr.toml`

```toml
[project]
name = "mi_juego"
version = "0.1.0"
divyr_version = ">=0.6.0"
resolution = [640, 360]     # Resolución lógica en píxeles [ancho, alto]
fps = 60                    # Reloj lógico fijo (FPS objetivo)
entry_point = "main.py"     # Script Python principal
window_title = "Mi Juego"   # Título de la ventana
scale = 2                   # Factor entero de escalado de ventana
mode = "2d"                 # "2d", "2.5d" o "3d"
backend = "auto"            # "auto" (Raylib GPU / Headless en --headless), "raylib" o "headless"
dependencies = []           # Paquetes PyPI opcionales (ej. ["sqlalchemy>=2.0", "requests"])

# Opcional para proyectos 2.5D / 3D:
[render3d]
fov = 52.0
near = 0.1
far = 200.0
ambient_color = [80, 90, 120]
msaa = true
vsync = true
```

### Dependencias Python del proyecto (ORM, red, etc.)

Puedes usar cualquier librería del ecosistema Python declarándola en `dependencies` dentro de `divyr.toml` o en un `requirements.txt` en la raíz del proyecto. Al pulsar **Play / Debug** o al **Exportar** (PyInstaller / Nuitka), `divyr-studio` inyecta automáticamente `--with` / `--with-requirements` en `uv run`.

### Ejecutar desde la terminal

```bash
# Ejecutar el proyecto directamente con Raylib
uv run --project engine divyr run mi_juego

# Ejecutar en modo headless (100% CPU, ideal para CI/tests sin GPU)
uv run --project engine divyr run mi_juego --headless --max-frames 120

# Ejecutar con el servidor de depuración IPC activo (puerto por defecto: 19890)
uv run --project engine divyr run mi_juego --debug-port 19890
```

---

## 2. La Filosofía DIV: Procesos, `yield frame()` y Señales

En lugar de programar un único bucle `update()` monolítico para todas las entidades, en Divyr cada entidad del juego (nave, enemigo, bala, explosión, controlador de oleadas) es un **`Process`** (2D) o **`Process3D`** (2.5D/3D) autónomo cuyo método `main(self)` es un generador de Python.

### Atributos clásicos de `Process` (2D)

| Atributo | Valor por defecto | Descripción |
| :--- | :---: | :--- |
| `x`, `y` | `0.0`, `0.0` | Posición en píxeles (pantalla o mundo si usa `scroll_id`). |
| `z` | `0` | Profundidad de dibujado 2D: **mayor `z` = más atrás**, **menor `z` = más delante** (convención clásica DIV). |
| `graph` | `None` | ID entero (`>= 1`) o alias (`str`) del gráfico dentro de `fpg`. `0` o `None` = invisible. |
| `fpg` | `None` | Objeto `Fpg` o ID entero. Si es `None`, usa el primer FPG cargado por defecto. |
| `size` | `100.0` | Escala porcentual (`100.0` = 100%, `200.0` = doble, `50.0` = mitad). |
| `angle` | `0.0` | Rotación en grados (sentido antihorario en pantalla). |
| `alpha` | `255` | Opacidad (`0` = transparente, `255` = opaco). |
| `flags` | `0` | Máscara de espejado: `FLAG_NONE` (`0`), `FLAG_FLIP_H` (`1`), `FLAG_FLIP_V` (`2`), `FLAG_FLIP_HV` (`3`). |
| `priority` | `0` | Orden de ejecución por fotograma (mayor `priority` se ejecuta primero). |
| `region` | `0` | Región de recorte (*clipping*) asignada (`0` = pantalla completa). |
| `scroll_id` | `None` | ID del plano de `Scroll` al que pertenece el proceso (`None` = coordenadas de pantalla). |

### El bucle de vida con `yield frame(porcentaje)`

- `yield frame()` o `yield frame(100)`: ejecuta 1 paso por fotograma (normal).
- `yield frame(200)`: salta 1 fotograma (1 paso cada 2 fotogramas).
- `yield frame(50)`: ejecuta 2 pasos dentro del mismo fotograma.
- Cuando `main()` termina, el proceso muere automáticamente (`DEAD`).

### Jerarquía y Señales (`signal()`)

Cuando un proceso `A` instancia otro proceso `B`, Divyr enlaza `B.father`, `A.son`, `B.bigbro`, `B.smallbro` y `A.children`.

| Señal | Efecto |
| :--- | :--- |
| `S_KILL` / `S_KILL_TREE` | Destruye el proceso (o toda su rama). |
| `S_SLEEP` / `S_SLEEP_TREE` | Detiene lógica y oculta el proceso. |
| `S_FREEZE` / `S_FREEZE_TREE` | Congela la lógica pero sigue dibujándose (ideal para pausas). |
| `S_WAKEUP` / `S_WAKEUP_TREE` | Reactiva procesos `SLEEPING` o `FROZEN`. |

---

## 3. Gráficos Modernos FPG (`.dfpg`) y Puntos de Control

Una librería gráfica FPG es una carpeta `.dfpg/` con `atlas.json` + PNGs. Puedes usar sus sprites en 2D, en interfaces `.dui` (incluyendo paneles 9-slice) y como personajes 2D dentro de mundos 3D (`Process3D`).

```python
fpg = divyr.load_fpg("assets/sprites.dfpg")

# get_point(1) devuelve las coordenadas exactas del punto de control 1 (ej. cañón o pies)
bx, by = self.get_point(1)
Bala(x=bx, y=by)
```

---

## 4. Colisiones 2D, Scroll 2D y Tilemaps

### Colisiones 2D *pixel-perfect* (`collision()`)

Divyr usa una detección en dos fases: *spatial hashing* en la fase rápida y máscaras de bits empaquetadas en CPU (`AlphaMask`) con soporte para rotación, escala y espejado.

```python
enemigo = self.collision(Enemigo)
if enemigo is not None:
    signal(enemigo, S_KILL)
    return
```

### Scroll 2D, Cámaras y Tilemaps JSON

```python
tilemap = divyr.Tilemap.load("assets/level1.tilemap.json")
scroll = divyr.start_scroll(scroll_id=0, tilemap=tilemap, target=jugador, smoothing=0.15)

if tilemap.is_solid(self.x, self.y + 8):
    en_suelo = True
```

---

## 5. Entrada, Audio (2D y 3D) y Textos Dinámicos

- **Entrada:** `key()`, `key_pressed()`, `key_released()`, `mouse_pos()`, `mouse_delta()`, `lock_cursor(True)`, `mouse_buttons()`, `mouse_pressed()`, `gamepad_axis()`, `gamepad_button()`.
- **Audio:** `load_sound()`, `play_sound(snd, volume=0.8, pan=0.0, pitch=1.0, position_3d=None, max_distance=30.0)`, `play_music()`, `stop_music()`. Al pasar `position_3d=self.position`, Divyr calcula automáticamente el volumen y paneo según la `Camera3D` activa.
- **Textos dinámicos (`write()`):**
  ```python
  hud_id = divyr.write(8, 6, lambda: f"SCORE: {score:05d}", color=(255, 240, 120), size=14)
  ```

---

## 6. Juegos 2.5D: Escenario 3D (`.glb`) + Sprites 2D (`.dfpg`)

Con `mode = "2.5d"` en `divyr.toml`, puedes combinar niveles 3D modelados en **Blender / Blockbench / TrenchBroom** (exportados a `.glb`) con sprites pixel-art clásicos de tus `.dfpg` compartiendo el mismo **Z-buffer** 3D.

### Puntos clave del modo 2.5D
1. **`Process3D` en modo sprite (`sprite_mode="quad_upright"`):** Dibuja el gráfico de tu `.dfpg` como un *quad* vertical en espacio 3D con shader *alpha-cutout* automático (los píxeles transparentes no recortan el escenario) y espejado `FLAG_FLIP_H`.
2. **`blob_shadow=True`:** Proyecta automáticamente una sombra circular sobre la plataforma 3D debajo del personaje para que el jugador lea siempre con exactitud dónde va a aterrizar.
3. **`spawn_from_glb()`:** Lee los nodos vacíos del `.glb`:
   - Los nodos `collider_*` / `colision_*` se registran solos como colisionadores estáticos en `CollisionSystem3D`.
   - Los marcadores `spawn_player`, `spawn_coin_*`, `spawn_enemy_*`, etc. lanzan automáticamente tus procesos Python en las coordenadas exactas del nivel.

```python
from divyr import (
    BoxCollider, Camera3D, FLAG_FLIP_H, FLAG_NONE, FogConfig, Light3D,
    Process3D, Vec3, add_light, frame, key, key_pressed, load_fpg,
    load_model, raycast, run, set_camera_3d, set_fog, spawn_from_glb,
)

class Heroe25D(Process3D):
    def __init__(self, marker):
        super().__init__(
            x=marker.x, y=marker.y, z=marker.z,
            graph="hero_idle",
            sprite_mode="quad_upright",   # Sprite 2D vertical en mundo 3D
            pixels_per_unit=14.0,
            blob_shadow=True,             # Sombra en el suelo al saltar
            collider=BoxCollider((0.75, 1.1, 0.75)),
        )
        self.vy = 0.0

    def main(self):
        while True:
            if key("right"):
                self.x += 0.13
                self.flags = FLAG_NONE
            if key("left"):
                self.x -= 0.13
                self.flags = FLAG_FLIP_H
            if key_pressed("space") and self.ground_y(0.7) is not None:
                self.vy = 0.30
            self.vy -= 0.018
            hit = raycast(self.position, Vec3(0, -1, 0), max_distance=0.65, ignore=self)
            if self.vy <= 0 and hit is not None:
                self.y = hit.point.y + 0.55
                self.vy = 0.0
            else:
                self.y += self.vy
            yield frame()
```

Consulta el ejemplo completo en `examples/platformer_25d_demo/`.

---

## 7. Juegos 3D Completos (`Process3D`, `Camera3D`, Luces y Niebla)

Con `mode = "3d"`, cada entidad `Process3D` puede cargar modelos `.glb`/`.gltf`/`.obj` o primitivas procedimentales (`create_cube_model`, `create_sphere_model`, etc.), usar colisionadores 3D (`BoxCollider`, `SphereCollider`, `CapsuleCollider`), iluminación dinámica (`Light3D`) y niebla (`FogConfig`), manteniendo el HUD en `.dui`/`.dcss` superpuesto encima.

```python
from divyr import (
    Camera3D, CapsuleCollider, FogConfig, Light3D, Process3D,
    add_light, frame, key, load_model, set_camera_3d, set_fog,
)

class Caballero3D(Process3D):
    def __init__(self, marker, cam: Camera3D):
        super().__init__(
            x=marker.x, y=marker.y, z=marker.z,
            model=load_model("assets/models/hero_knight.glb"),
            collider=CapsuleCollider(radius=0.45, height=1.2),
            blob_shadow=True,
        )
        self.cam = cam
        self.orbit_yaw = 0.0

    def main(self):
        while True:
            if key("q"):
                self.orbit_yaw -= 2.2
            if key("e"):
                self.orbit_yaw += 2.2
            if key("w"):
                self.advance_3d(0.15, yaw=self.orbit_yaw)
            self.cam.orbit(self.position, yaw_deg=self.orbit_yaw, pitch_deg=30.0, distance=10.5)
            yield frame()
```

- **Sistema de coordenadas 3D:** Mano derecha (`+X` derecha, `+Y` arriba, `-Z` adelante).
- **Cámaras incluidas:** `cam.follow(...)` (2.5D / TPS suavizada), `cam.orbit(...)` (tercera persona orbital) y `cam.fps_look(...)` (primera persona con `lock_cursor(True)` y `mouse_delta()`).
- Consulta el ejemplo completo en `examples/dungeon_3d_demo/`.

---

## 8. VFX, Shaders de Post-Procesado, Iluminación 2D y Físicas Opcionales

Divyr v0.6.0 integra herramientas de *game feel* y acabado visual sin salir de Python:

### Post-procesado en 1 línea, partículas, *hit-stop*, *shake* y *tweens*

```python
from divyr import (
    ParticleEmitter, Process, add_effect, add_light_2d, camera_shake,
    frame, hit_stop, set_ambient_2d,
)

# 1. Activar efectos de pantalla completa (bloom, crt, vignette, chromatic_aberration, cel_shading, dof)
add_effect("vignette", intensity=0.4)
add_effect("bloom", intensity=0.55, threshold=0.65)

# 2. Iluminación 2D mediante Lightmap en RenderTexture2D
set_ambient_2d((32, 36, 58))
antorcha = add_light_2d(160, 120, radius=110.0, color=(255, 190, 100), intensity=1.1)

# 3. Pool de partículas 2D o 3D (sin crear cientos de corrutinas)
chispas = ParticleEmitter(mode="3d", max_particles=128, gravity=-4.5)
chispas.emit(16, x=0.0, y=1.2, z=0.0)

# 4. Impacto cinematográfico dentro de un Process / Process3D
self.flash(frames=6, color=(255, 255, 255))
camera_shake(intensity=0.35, duration_frames=12)
hit_stop(3)
yield from self.tween("size", 130.0, duration_frames=12, ease="ease_out_back")
```

### Físicas rígidas opcionales (`pymunk` 2D y `rapier3d` 3D)

Añade `pymunk>=6.9.0` (2D) o `rapier3d>=0.30.0` + `numpy>=1.26.0` (3D) en `dependencies` de `divyr.toml` (o instala el extra `divyr[physics]`):

```python
# En un Process 2D:
self.enable_physics(body_type="dynamic", shape="box", mass=1.5, friction=0.6, elasticity=0.2)
self.apply_impulse(0.0, -240.0)

# En un Process3D:
self.enable_physics_3d(body_type="dynamic", shape="sphere", mass=2.0, radius=0.5, restitution=0.3)
self.apply_impulse_3d(0.0, 5.0, -3.0)
```

### Escenas declarativas (`*.scene.json`) y `Scene3DEditor`

Edita escenas 2.5D y 3D visualmente en **Divyr Studio** (con viewport acelerado por hardware `egui_glow` y bloqueo lateral 2.5D) y cárgalas en una línea con `load_scene_3d("scenes/level1.scene.json", registry={...})`.

---

## 9. Flujo de Trabajo en `divyr-studio` (IDE en Rust)

Ejecuta el IDE con `cd ide && cargo run --release` para acceder a:

1. **Gestor de Proyectos y Plantillas (2D, 2.5D y 3D):** Crea proyectos listos para ejecutar (`Blank`, `Shmup`, `Platformer`, `2.5D Platformer`, `3D Starter`) y edita `divyr.toml` (`mode`, `[render3d]`, resolución, dependencias).
2. **Editor de Código Python y GLSL:** Resaltado de sintaxis para Python (con toda la API v0.6.0), `.dui`, `.dcss` y shaders GLSL (`.vs`/`.fs`/`.glsl`) con recarga en caliente (`reload_shader`) al guardar.
3. **Compositor Visual de Escenas 3D/2.5D (`Scene3DEditor`) y Visor `.glb`/`.obj`:** Viewport OpenGL acelerado por hardware (`egui_glow`) con cuadrícula, ejes, gizmos de luces/colisionadores, bloqueo de vista lateral 2.5D, inspector de propiedades y guardado en `scenes/*.scene.json`.
4. **Editor FPG (`.dfpg`), Pixel Art, Tilemaps y UI Visual (`.dui`/`.dcss`):** Creación de sprites, puntos de control, 9-slice, `normal_map`, interfaces con vista en vivo y sintetizador retro SFX.
5. **Depurador e Inspector IPC v1.3:** Árbol de procesos 2D/3D con **edición de transformaciones en vivo** (`set_process_transform`), señales, pestaña **Scene 3D** (cámara, luces, niebla, contadores de física 2D/3D, checkboxes en vivo de post-procesado `set_post_effects` e interruptores de debug draw).
6. **Asistente de Exportación:** Genera ejecutables autocontenidos (Linux / Windows) o paquetes `.deb` con **PyInstaller** o **Nuitka** incluyendo automáticamente Raylib, dependencias opcionales de física (`pymunk`/`rapier3d`/`numpy`) y todos los assets (`models/`, `shaders/`, `scenes/`, `ui/`, `.dfpg`).

---

## 10. Tutorial Rápido 2D: Tu Primer Minijuego sin Assets Externos

Crea una carpeta `mi_arcade/` con `divyr.toml` y `main.py` usando `divyr.Surface` (100% libre de dependencias externas):

```python
import random
import divyr
from divyr import Process, Rect, Surface, frame, key, key_pressed, signal, S_KILL, write

score = 0


def crear_sprites_en_memoria():
    """Crea un FPG procedimental en memoria usando divyr.Surface."""
    fpg = divyr.create_fpg("arcade")

    nave = Surface((16, 16))
    nave.draw_rect((80, 220, 255), Rect(6, 1, 4, 14), border_radius=2)
    nave.draw_rect((40, 140, 235), Rect(2, 8, 12, 6), border_radius=2)
    fpg.add_surface(1, nave, alias="nave", control_points={0: (8, 8), 1: (8, 0)})

    bala = Surface((4, 8))
    bala.fill((255, 240, 100))
    fpg.add_surface(2, bala, alias="bala")

    enemigo = Surface((14, 14))
    enemigo.draw_rect((255, 80, 100), Rect(1, 1, 12, 12), border_radius=3)
    fpg.add_surface(3, enemigo, alias="enemigo")
    return fpg


class Bala(Process):
    def main(self):
        self.graph = "bala"
        self.z = -1
        while self.y > -10:
            self.y -= 5.0
            hit = self.collision(Enemigo)
            if hit is not None:
                global score
                score += 100
                signal(hit, S_KILL)
                return
            yield frame()


class Enemigo(Process):
    def main(self):
        self.graph = "enemigo"
        self.x = random.uniform(16, 304)
        self.y = -12
        velocidad = random.uniform(1.0, 2.2)
        while self.y < 260:
            self.y += velocidad
            self.angle += 2.0
            yield frame()


class Jugador(Process):
    def main(self):
        self.graph = "nave"
        self.x, self.y = 160, 210
        cooldown = 0
        while True:
            if key("left"):
                self.x = max(12, self.x - 3.0)
            if key("right"):
                self.x = min(308, self.x + 3.0)
            if cooldown > 0:
                cooldown -= 1
            if (key("space") or key_pressed("z")) and cooldown == 0:
                bx, by = self.get_point(1)
                Bala(x=bx, y=by)
                cooldown = 8
            yield frame()


class Controlador(Process):
    def main(self):
        crear_sprites_en_memoria()
        write(8, 6, lambda: f"SCORE: {score:05d}", color=(255, 255, 255), size=14)
        Jugador()
        while True:
            Enemigo()
            for _ in range(30):
                yield frame()


if __name__ == "__main__":
    divyr.run(Controlador, width=320, height=240, fps=60, title="Mi Arcade Divyr", scale=3)
```

---

## 11. Ejemplos Completos Incluidos

Explora los 6 juegos de ejemplo en `examples/`:

- **`examples/shmup_demo/`**: *Shoot'em up* vertical 2D con más de 50 procesos simultáneos, `get_point()`, explosiones animadas y colisiones *pixel-perfect*.
- **`examples/platformer_demo/`**: Plataformas 2D clásico con `Tilemap.load()`, `Scroll` + `Camera`, colisiones contra tiles sólidos y enemigos patrullando.
- **`examples/ui_demo/`**: Demostración completa del sistema de UI declarativo `.dui` + `.dcss` (Flexbox, 9-slice, `<input>`, `<slider>`, `<scroll>`, transiciones y espacio `window`).
- **`examples/platformer_25d_demo/`**: Plataformas **2.5D** con escenario 3D `.glb`, `spawn_from_glb()`, sprites 2D `quad_upright` con *blob shadows*, `Camera3D` de seguimiento lateral, `raycast()` y HUD `.dui`.
- **`examples/dungeon_3d_demo/`**: Arena/mazmorra **3D** completa con modelos `.glb`, `Process3D`, cámara orbital TPS (`Camera3D.orbit`), luces múltiples (`Light3D`), niebla (`FogConfig`), `CollisionSystem3D` y HUD `.dui`.
- **`examples/lumen_crypt_demo/`**: Mazmorra 2D con **iluminación dinámica** (`set_ambient_2d`, hasta 16 luces `Light2D` simultáneas con parpadeo orgánico), braseros encendibles, proyectiles luminosos, post-procesado `bloom` + `vignette`, partículas 2D y HUD `.dui` en espacio `window`.

Consulta también la [Referencia de la API (`docs/API_REFERENCE.md`)](API_REFERENCE.md) y la [Especificación Técnica (`docs/SPEC.md`)](SPEC.md).
