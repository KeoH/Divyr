# Impacto de Usar Raylib en la Parte 2D de Divyr

> **Nota rápida:** Este análisis asume que te refieres a **Raylib** (la librería 2D/3D recomendada en la comparativa anterior). Al final del documento incluyo una breve aclaración por si te referías literalmente a **Ray Tracing** (iluminación por trazado de rayos).

---

## 1. Respuesta Corta

* **¿Cambia la forma de programar los juegos en Divyr?** **No, en absoluto (0 % cambios).**
* **¿Habría que rehacer la arquitectura del motor?** **No.** El corazón estilo DIV (`Process`, `yield frame()`, `signal()`, jerarquías, IPC con Rust y todo `divyr-studio`) permanece exactamente igual.
* **¿Qué cambia en la práctica?** Solo la capa interna de dibujo, entrada y audio (`renderer.py`, cargador de texturas y sonido). De hecho, **usar Raylib simplifica varias partes difíciles del plan 2D** y te evita tener que mantener dos motores distintos cuando añadas 3D.

---

## 2. El Código de los Juegos No Cambia Nada

Como **Divyr** encapsula el motor gráfico detrás de la clase `Process` y del planificador de corrutinas, el programador del juego **nunca llama directamente ni a Pygame ni a Raylib**.

Un juego 2D en Divyr se escribe exactamente igual con ambos backends:

```python
class NaveJugador(Process):
    def main(self):
        self.fpg = "naves"
        self.graph = 1
        self.x, self.y = 160, 200
        self.size = 100
        self.angle = 0

        while True:
            if key("LEFT"):
                self.x -= 3
            if key("RIGHT"):
                self.x += 3
            if key("SPACE"):
                Disparo(self.x, self.y - 12)
            yield self.frame()
```

Tanto la estructura de archivos del proyecto (`divyr.toml`, paquetes FPG con `atlas.json` + PNGs) como el flujo de trabajo dentro del IDE en Rust (`divyr-studio`) se mantienen **100 % idénticos**.

---

## 3. Qué Mejora en 2D al Pasar de Pygame a Raylib

Sorprendentemente, cambiar `pygame-ce` por `Raylib` no es un sacrificio para el 2D; en varios aspectos técnicos es una mejora clara:

| Aspecto 2D | Con `pygame-ce` (CPU / SDL2) | Con `Raylib` (GPU / OpenGL) |
| :--- | :--- | :--- |
| **Rotación y escalado (`angle`, `size`)** | Costoso en CPU (`rotozoom`). Obligaba a programar una **caché LRU** para no hundir los FPS. | **Gratis en GPU** (`draw_texture_pro`). Puedes rotar, escalar, espejar y teñir miles de sprites sin caché manual. |
| **Cámaras y Scroll 2D** | Hay que calcular manualmente desplazamientos y recortes en cada sprite. | Incluye `Camera2D` nativa (seguimiento, zoom, rotación) y recortes por GPU (`scissor mode`). |
| **Resolución retro (Pixel Art)** | Escalado por superficie o `SCALED` en SDL2. | `RenderTexture2D` nativo: dibujas tu juego a `320x240` y la GPU lo reescala nítido a cualquier monitor. |
| **Efectos visuales (Shaders)** | No soporta shaders directamente sobre superficies Pygame. | Soporte nativo de shaders GLSL (destellos al recibir daño, filtros CRT, cambios de paleta, iluminación 2D). |
| **Salto a 3D / Modo 8** | Imposible sin acoplar otro motor aparte. | **En la misma ventana**, pudiendo mezclar un mundo 3D con un HUD 2D de Divyr encima sin esfuerzo. |

---

## 4. El Único Punto Extra a Tener en Cuenta en 2D

Hay un único detalle en el que `pygame-ce` te lo daba todo más masticado que `Raylib`:

1. **Colisiones *pixel-perfect* (`collision()`):**
   * `pygame-ce` trae `pygame.mask.from_surface` ya hecho en C.
   * `Raylib` trae colisiones rápidas por rectángulos (`check_collision_recs`) y círculos, pero **no incluye máscaras de píxeles rotadas** de serie.
   * **Cómo resolverlo de forma limpia en Divyr:**
     * **Por defecto (rápido y suficiente para el 90 % de juegos 2D):** Colisiones por *hitbox* (rectángulos/círculos) o caja orientada, aceleradas con *spatial hashing*.
     * **Modo *pixel-perfect* estilo DIV (opcional):** Al cargar un FPG en memoria, generas una pequeña máscara de bits en CPU a partir de los píxeles del PNG (una sola vez al cargar el recurso) y solo la compruebas cuando la fase rápida por rectángulos detecta solapamiento.
2. **Ciclo de vida de texturas en VRAM:**
   * En Raylib las texturas se cargan en la GPU (`load_texture`) después de abrir la ventana y deben liberarse al descargar el FPG (`unload_texture`). Como esto ocurre dentro de tu clase interna `FPG`, es completamente transparente para el usuario del motor.

---

## 5. Qué Partes del Plan de Trabajo Cambian (y Cuáles No)

* **Sin cambios (85 % del proyecto):**
  * Fase 0 (Monorepo, `divyr.toml`, formato FPG abierto, protocolo IPC).
  * Fase 1 lógica (`Process`, `Scheduler`, `yield frame(porcentaje)`, jerarquías y `signal()`).
  * Fase 3, 4 y 5 completas (`divyr-studio` en Rust, editor de código, editor FPG, editor pixel art, visor de audio, depurador en vivo por TCP).
  * Fase 6 (Exportación a ejecutables).
* **Ajustes pequeños (15 % del proyecto):**
  * En la **Fase 1**: el renderizador usa `pyray` en lugar de `pygame-ce` y **eliminamos la tarea de programar la caché LRU de `rotozoom`** (ya no hace falta).
  * En la **Fase 2**: implementamos las colisiones en dos fases (*spatial hashing* + *hitboxes* / máscara de bits propia) y aprovechamos `Camera2D` de Raylib para el scroll.
  * **Nueva Fase opcional (3D / Modo 8):** Añadir `Process3D`, cámara 3D, carga de modelos `.glb`/`.obj` y *billboards* sobre exactamente la misma ventana y bucle que ya construiste.

---

## 6. Nota Adicional: ¿Y Si Te Referías Literalmente a *Ray Tracing*?

Por si no fue un error de dictado y te referías a **iluminación por trazado de rayos (*Ray Tracing*)**:

* El *Ray Tracing* no es un motor de videojuegos, sino una técnica de renderizado para calcular luces, sombras y reflejos realistas.
* En 2D no suele usarse *ray tracing* de hardware (RTX), sino **iluminación 2D por *raymarching* / sombras en *fragment shaders***.
* Usar **Raylib** como backend precisamente te abre la puerta a añadir ese tipo de efectos de luz y sombras 2D mediante shaders en el futuro, **sin cambiar ni una sola línea de cómo se programan los procesos del juego**.