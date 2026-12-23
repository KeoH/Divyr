# Físicas, Iluminación y Efectos Visuales en Divyr (sobre Raylib)

Una de las grandes virtudes de usar **Raylib** como backend es que funciona como un conjunto de piezas ligeras: Raylib se encarga del renderizado por GPU, shaders, audio y entrada, y encima puedes acoplar librerías especializadas de C o Rust —exponiéndolas siempre a través de una API sencilla estilo DIV en **Divyr**— para conseguir acabados profesionales sin hinchar el motor.

---

## 1. Físicas (2D y 3D): Dos Niveles Según el Tipo de Juego

Un error habitual al crear un motor es forzar físicas de cuerpos rígidos para todo. En la práctica, conviene ofrecer **dos modos opcionales** que el programador del juego elige según necesite:

### A. Físicas "Arcade / Cinemáticas" (Integrado en Divyr)
Para juegos de plataformas precisos (*Celeste*, *Mario*), *shoot'em ups* o *boomer shooters* estilo Modo 8, un motor de físicas realista suele estorbar porque hace los controles "resbaladizos".
* **Cómo funciona:** Colisiones rápidas AABB / círculos / cápsulas contra *tilemaps* o cajas 3D + rayos (*raycasts* integrados en Raylib como `get_ray_collision_box` o `get_ray_collision_mesh`).
* **Ventaja:** Control exacto al píxel, salto con *coyote time*, *jump buffering* y cero comportamientos impredecibles.

### B. Físicas de Cuerpos Rígidos (Simulación Real)
Para juegos con cajas apilables, vehículos, cuerdas, rebotes realistas, proyectiles con gravedad o destrucción:
* **En 2D → `pymunk` (`pip install pymunk`):**
  * Envoltorio en Python del motor **Chipmunk2D** (escrito en C). Muy maduro, rapidísimo, con soporte activo para Python moderno (3.12–3.15) y ruedas precompiladas.
  * Soporta cuerpos dinámicos/estáticos/cinemáticos, fricción, rebote (*restitution*), resortes, articulaciones (*joints*) y sensores.
* **En 3D → `rapier3d` (`pip install rapier3d`):**
  * Bindings oficiales en Python del motor **Rapier** (escrito en **Rust** con PyO3).
  * Encaja como anillo al dedo con el ecosistema de Divyr: es multihilo, libera el GIL de Python durante la simulación (`step()`), soporta determinismo y es muchísimo más moderno que librerías antiguas como PyBullet.

### Cómo se vería desde un Proceso de Divyr
El motor sincroniza automáticamente el mundo físico con las coordenadas `x, y, z, angle` de cada `Process` antes de ejecutar el `yield frame()`, ocultando toda la complejidad de `pymunk` o `rapier3d`:

```python
class CajaMadera(Process):
    def main(self):
        self.graph = "caja.png"
        self.x, self.y = 200, 50

        # Divyr registra el cuerpo en pymunk y lo destruye al morir el proceso
        self.enable_physics(shape="box", mass=2.0, friction=0.6, bounce=0.2)

        while True:
            if key_pressed("SPACE"):
                self.apply_impulse(0, -300)
            yield self.frame()  # El motor actualiza self.x, self.y y self.angle solo
```

---

## 2. Iluminación y Sombras en Raylib

Como Raylib corre sobre OpenGL con soporte nativo de **RenderTextures** y **Shaders GLSL**, puedes incluir un sistema de iluminación muy resultón con muy pocas líneas de código interno.

### Iluminación 2D (3 Niveles de Calidad)
1. **Mapa de Luz (*2D Lightmap*) — El más rentable:**
   * Se crea una `RenderTexture2D` del tamaño de la pantalla rellena con el color de luz ambiental (ej. azul oscuro para una noche).
   * Sobre esa textura se dibujan sprites de luces suaves (gradientes radiales con color, intensidad y parpadeo de antorcha) usando mezcla aditiva (`BLEND_ADDITIVE`).
   * Finalmente se superpone esa textura sobre la escena del juego con mezcla multiplicativa (`BLEND_MULTIPLIED`).
   * *Resultado:* Atmosfera espectacular a 60+ FPS con coste casi nulo.
2. **Sombras 2D Dinámicas:**
   * A partir de los bloques sólidos del *tilemap*, se proyecta un polígono de visibilidad (*2D raycasting*) alrededor de cada foco de luz o se calcula un mapa de sombras en un *fragment shader*.
3. **Normal Maps en Pixel Art (Efecto *Dead Cells* / *Sea of Stars*):**
   * Cada sprite en tu formato **FPG** puede tener opcionalmente una segunda imagen (`sprite_normal.png`).
   * Un *fragment shader* de ~40 líneas en Raylib calcula cómo inciden las luces 2D sobre la superficie del sprite, dando sensación de relieve y volumen real a gráficos pixel art.

### Iluminación 3D (Sencilla y Estilizada)
Raylib incluye ejemplos oficiales de shaders de luz (`rlights`) muy fáciles de adaptar a Python enviando *uniforms* al shader:
* **Luces direccionales (sol), puntuales (lámparas) y focos (linterna).**
* **Niebla por distancia (*Distance Fog*):** Esencial en 3D sencillo o Modo 8; aporta profundidad, oculta el horizonte y crea una estética retro/atmosférica inmediata.
* **Cel-Shading (Toon Shader):** Iluminación por bandas de color planas + contorno oscuro, ideal para que modelos 3D sencillos luzcan artísticos sin necesitar texturas fotorrealistas.
* **Shadow Maps básicos:** Una pasada de profundidad desde la luz principal para proyectar sombras en tiempo real.

---

## 3. Post-Procesado de Pantalla Completa (Shaders "Preset")

Esta es la técnica que más eleva la calidad visual de un juego con menos esfuerzo para el desarrollador. En el bucle de renderizado de Divyr:

```text
[Escena 2D / 3D] ──▶ RenderTexture2D ──▶ [Cadena de Shaders] ──▶ Pantalla Final
```

En lugar de obligar a quien hace juegos en Divyr a escribir GLSL, **Divyr puede traer efectos listos para activar con una sola línea** (y permitir shaders propios a usuarios avanzados):

* **Bloom / Glow:** Hace que disparos láser, fuego, magia o neones brillen suavemente.
* **Filtro CRT / Scanlines / Curvatura:** Perfecto para juegos retro 2D o estilo Modo 8.
* **Destello de impacto (*Hit-Flash*):** Un shader rápido en un `Process` que pinta todo el sprite de blanco puro durante 2 fotogramas cuando recibe daño (`self.flash(frames=3)`).
* **Aberración cromática y Viñeta:** Para golpes fuertes, explosiones o poca salud.
* **Reflejos y distorsión de agua:** Desplazamiento sinusoidal por shader en regiones concretas.
* **Palette Swap:** Cambiar los colores de un enemigo en GPU usando una paleta de referencia (muy clásico en juegos estilo 16-bit).

Ejemplo de uso desde Python en Divyr:
```python
camera.add_effect("bloom", intensity=0.6)
camera.add_effect("crt", scanlines=0.25)
```

---

## 4. "Game Feel" (Juice): Lo Que Hace Que un Juego Se Sienta Profesional

Muchas veces lo que diferencia un prototipo plano de un gran juego indie no son los polígonos, sino la **respuesta táctil y visual**:

| Sistema | Cómo implementarlo en Divyr | Ventaja de la arquitectura DIV |
| :--- | :--- | :--- |
| **Sistema de Partículas** | Un `ParticleEmitter` nativo con *pool* de datos en listas/arrays (chispas, humo, polvo, lluvia) dibujado en bloque con Raylib. | Evita crear 2.000 corrutinas Python a la vez; miles de partículas a 60 FPS estables. |
| **Hit-Stop (Pausa de impacto)** | Congelar la lógica de procesos durante 2–5 fotogramas cuando una espada o bala impacta. | Trivial gracias al `Scheduler` de Divyr y al sistema de señales (`S_FREEZE`). |
| **Camera Shake y Suavizado** | Desplazamiento aleatorio amortiguado + interpolación exponencial sobre `Camera2D` / `Camera3D`. | Una sola llamada: `camera.shake(intensity=6, frames=12)`. |
| **Tweens y Curvas (*Easing*)** | Interpolaciones suaves (`ease_out_back`, `ease_in_out_quad`) para menús, rebotes y apariciones. | Encaja de maravilla con `yield`: `yield from self.tween("size", 120, frames=10, ease="out_back")`. |
| **Audio Dinámico** | Variación ligera de tono en cada disparo/paso (`set_sound_pitch`) y paneo izquierdo/derecho según posición `x` respecto a la cámara. | Elimina la monotonía sonora con 3 líneas de código en el motor. |

---

## 5. Cómo Aprovechar Esto en `divyr-studio` (IDE en Rust)

Tener el IDE en Rust abre la puerta a herramientas visuales que multiplican la productividad con estos efectos:

* **Editor de Cajas de Colisión en el Gestor FPG:** Igual que colocas los puntos de control en un sprite, puedes dibujar su *hitbox* o polígono físico y guardarlo en `atlas.json`.
* **Visor de Partículas y Shaders en Vivo:** Un panel donde ajustas color, velocidad, gravedad o intensidad de *bloom* con deslizadores y copias la configuración directa a tu proyecto.
* **Capas de Depuración por IPC (Fase 5):** Botones en la barra de debug del IDE para encender/apagar en el juego en ejecución:
  * Ver *hitboxes* y cuerpos físicos (`pymunk` / `rapier3d`).
  * Ver radios de luces y puntos de control.
  * Ver vectores de velocidad y raycasts.

---

## 6. Hoja de Ruta Recomendada (Sin Sobrecargar el Inicio)

Para no frenar el lanzamiento del núcleo de Divyr, lo más inteligente es añadir estas capacidades por capas incrementales:

1. **En el núcleo inicial (Fases 1–2):** `Camera2D` con *shake*, *hit-stop*, *hit-flash*, *tweens* con `yield` y un emisor sencillo de partículas (esfuerzo bajo, mejora visual enorme).
2. **Expansión Visual 2D:** *Lightmap* 2D en `RenderTexture2D` y 3–4 shaders de post-procesado *preset* (Bloom, CRT, Viñeta).
3. **Módulo de Físicas Opcional:** Integrar `pymunk` (2D) detrás de `self.enable_physics(...)`.
4. **Expansión 3D / Modo 8:** Añadir `Process3D`, shaders de luz + niebla en Raylib y, si hace falta simulación 3D real, conectar `rapier3d`.