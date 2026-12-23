# Viabilidad: Juego de Plataformas 2.5D en Divyr (Escenario 3D + Sprites 2D)

**Veredicto corto:** **Sí, totalmente.** De hecho, este estilo híbrido (conocido como **2.5D** o **HD-2D**, al estilo de *Paper Mario*, *Octopath Traveler*, *Klonoa* o *Cult of the Lamb*) es **uno de los mejores casos de uso posibles** para la combinación que hemos elegido (**Python estilo DIV + Raylib + `divyr-studio` en Rust**).

No necesitarías cambiar de tecnología ni de backend; solo conviene tener claros cinco detalles técnicos clave desde el diseño para que los sprites 2D se integren de forma orgánica en el mundo 3D y no parezcan "pegatinas" flotando encima.

---

## 1. Por Qué Encaja Tan Bien con Divyr + Raylib

* **Un solo mundo, un solo Z-Buffer (profundidad real):** En Raylib, tanto los modelos 3D del escenario como los sprites 2D colocados en el espacio 3D comparten el mismo búfer de profundidad. Eso significa que tu personaje 2D puede pasar automáticamente **por detrás de una columna 3D**, salir **por delante de un muro**, saltar sobre plataformas con volumen y beneficiarse del **paralaje real** de la cámara en perspectiva sin programar ni un solo plano de scroll manual.
* **Aprovechas al 100 % las herramientas 2D de `divyr-studio`:** Tus personajes, animaciones, puntos de control (ej. dónde sale una espada o un disparo) y *hitboxes* siguen viviendo en tus paquetes **FPG** creados en tu propio IDE.
* **La programación estilo DIV se mantiene intacta:** Para quien programa el juego, el jugador o un enemigo sigue siendo un proceso con `yield frame()`, solo que moviéndose en `(x, y, z)` y dibujando un gráfico de un FPG en el mundo 3D:

```python
class Heroe(Process3D):
    def main(self):
        self.fpg = "heroe"
        self.graph = 1
        self.sprite_mode = "quad_upright"  # Sprite 2D vertical dentro del mundo 3D
        self.x, self.y, self.z = 0.0, 2.0, 0.0
        self.cast_shadow = True

        while True:
            if key("RIGHT"):
                self.x += 0.12
                self.flags = 0             # Mirando a la derecha
            if key("LEFT"):
                self.x -= 0.12
                self.flags = FLIP_H        # Espejo horizontal clásico de DIV
            yield self.frame()
```

---

## 2. Los 5 Detalles Técnicos Clave para Que Quede Bien (y No "Pegado")

Para pasar de un prototipo básico a un 2.5D que luzca de verdad, el motor **Divyr** tendrá que resolver cinco puntos concretos sobre Raylib (todos completamente factibles):

### 1. Recorte de Transparencias (*Alpha Cutout*) en el Z-Buffer
* **El problema:** Un sprite 2D es un rectángulo con píxeles transparentes alrededor del personaje. Si se dibuja tal cual en un mundo 3D, esos píxeles invisibles escriben en el búfer de profundidad y pueden "borrar" o recortar árboles, muros o enemigos que estén detrás.
* **La solución en Divyr:** Un *fragment shader* de unas 10 líneas (`if (color.a < 0.1) discard;`) activado por defecto para sprites en 3D. Esto hace que solo los píxeles visibles del personaje interactúen con la profundidad del escenario 3D. (Para sprites semitransparentes como fantasmas o humo, el motor simplemente los dibuja al final ordenados de lejos a cerca).

### 2. Quads 3D vs. Billboards Puros
* **El matiz:** Un *billboard* clásico (como en *Doom* / Modo 8) gira siempre hacia la cámara en todos los ejes. En un plataformas donde la cámara mira ligeramente desde arriba, eso puede hacer que los personajes se inclinen de forma rara o atraviesen el suelo.
* **La solución en Divyr:** Soportar dos modos para sprites en 3D:
  * **Quad fijo o cilíndrico (`quad_upright`):** El sprite se dibuja como un plano 3D de 2 triángulos que se mantiene vertical (o gira solo en el eje Y), ideal para plataformas 2.5D y efecto "recortable" tipo *Paper Mario* (¡incluso permitiendo girar al personaje en 3D al cambiar de dirección!).
  * **Billboard completo (`billboard`):** Ideal para partículas, iconos o Modo 8.

### 3. Iluminación y Sombras para Integrar el Sprite en el Escenario
Si el escenario 3D tiene luces y sombras pero el sprite 2D se dibuja "plano" sin luz, cantará muchísimo. Con Raylib tienes dos recursos muy potentes:
* **Sprites iluminados:** Al dibujar el sprite como un *quad* 3D (y no solo como textura sin luz), puede recibir el mismo shader de iluminación 3D que el escenario (oscurecerse en cuevas, teñirse con el naranja de una antorcha, entrar en la niebla) e incluso usar *normal maps*.
* **Sombras en plataformas (vital para la jugabilidad):**
  * **Sombra proyectada simple (*Blob Shadow*):** Un rayo (*raycast*) vertical desde los pies del personaje hacia el suelo 3D que dibuja un círculo oscuro justo debajo. En un plataformas 2.5D/3D, **esto es indispensable** para que el jugador sepa exactamente dónde va a aterrizar al saltar.
  * **Sombra real (*Shadow Map*):** Al usar *alpha cutout*, el sprite 2D puede proyectar su silueta real pixelada sobre las plataformas 3D.

### 4. Colisiones y Físicas: Depende de Cómo Se Mueva el Jugador
Aquí hay dos variantes de plataformas 2.5D con distinta complejidad:
* **Variante A — Movimiento 2D puro sobre escenario 3D** (como *Klonoa*, *LittleBigPlanet* o *Metroid Dread*): El escenario es 3D, pero el jugador solo se mueve en X (izquierda/derecha) e Y (saltar/caer) con `z = 0`.
  * *Ventaja enorme:* Puedes usar colisiones arcade 2D o `pymunk` (superprecisas y facilísimas de ajustar) aunque todo lo que se ve sea 3D.
* **Variante B — Movimiento libre en profundidad** (como *Paper Mario* o *Super Mario 3D World*): El jugador puede moverse también hacia el fondo y hacia la cámara (X, Y y Z).
  * *Cómo se resuelve:* Colisiones 3D (cápsula/caja del jugador + *raycasts* al suelo contra la malla de colisión del escenario usando las funciones de colisión de Raylib o **`rapier3d`**).

### 5. ¿Dónde Se Crean los Escenarios 3D? (Punto Crítico para `divyr-studio`)
Este es el único punto donde conviene ser **muy realista** para no sobredimensionar el IDE en Rust:
* En nuestro plan, `divyr-studio` incluye editor de código, editor FPG, pixel art y *tilemaps* 2D, pero **construir un editor de escenarios 3D completo dentro de Rust multiplicaría por 3 el tamaño y el tiempo del proyecto**.
* **El flujo de trabajo recomendado (estándar en la industria indie):**
  1. Modelas y montas tus niveles 3D en herramientas gratuitas y maduras como **Blender**, **Blockbench** (genial para low-poly/pixel art 3D) o **TrenchBroom** (rapidísimo para geometría de plataformas y bloques).
  2. Exportas el nivel como **`.glb` / `.gltf`**.
  3. **Integración inteligente en Divyr:** Cuando cargas `nivel1.glb` en Divyr, el motor lee automáticamente los nombres o etiquetas de los objetos vacíos (*empties*) dentro del archivo 3D (por ejemplo `spawn_player`, `spawn_enemigo_slime`, `moneda_01`, `colision_suelo`) y **lanza automáticamente los procesos de Python correspondientes** en esas coordenadas `(x, y, z)`.
  4. `divyr-studio` detecta cuando guardas de nuevo el `.glb` desde Blender/Blockbench y recarga el nivel al instante (*hot-reload*).

---

## 3. ¿Es Esta Arquitectura lo Que Necesitas?

| Requisito para un Plataformas 2.5D | ¿Lo cubre nuestra propuesta actual? | Notas |
| :--- | :--- | :--- |
| Escenario 3D con perspectiva, luces y niebla | **Sí (Raylib)** | Soporta `.glb`/`.gltf`, luces por shader, *bloom* y *Depth of Field* (efecto HD-2D). |
| Personajes y enemigos en sprites 2D con animaciones | **Sí (FPG + `Process3D`)** | Necesita renderizarlos como *quads* 3D con shader *alpha-cutout*. |
| Precisión de salto, *coyote time* y sombras en los pies | **Sí (Scheduler + Raycasts)** | Muy fácil de programar con corrutinas `yield frame()` y *blob shadows*. |
| Físicas opcionales (plataformas móviles, cajas, rampas) | **Sí (`pymunk` o `rapier3d`)** | `pymunk` si el movimiento es en plano 2D; `rapier3d` si hay profundidad libre. |
| Edición de escenarios 3D dentro de `divyr-studio` | **No nativamente (vía Blender/Blockbench)** | Usar herramientas externas + carga de `.glb` con *spawners* de procesos es la opción más inteligente y realista. |

---

## 4. Qué Ajustaríamos en el Plan Si Este Es Tu Objetivo Principal

Si sabes que te ilusiona especialmente este tipo de juegos **2.5D (escenario 3D + sprites 2D)**, la arquitectura es exactamente la correcta, y solo merecería la pena hacer **dos ajustes de prioridad** antes de empezar:

1. **No dejar el 3D para el final (Fase 7):** En lugar de construir primero todo un sistema complejo de *tilemaps* y scroll 2D en el IDE y añadir el 3D al final, podríamos introducir el soporte base de **`Camera3D` + carga de `.glb` + sprites 2D en espacio 3D (*quads* con *alpha-cutout*)** mucho antes en el plan.
2. **Enfocar `divyr-studio` en lo que aporta más valor:** Mantener el editor de código, el **gestor FPG** (sprites, animaciones, puntos de control), el depurador visual en vivo y un **visor/inspector de escenas `.glb`** (para previsualizar el nivel y mapear marcadores a procesos Python), en lugar de invertir meses en construir un editor de niveles 3D propio.