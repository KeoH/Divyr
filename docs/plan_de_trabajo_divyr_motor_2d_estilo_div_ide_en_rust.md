# Plan de Trabajo: Divyr (Motor 2D estilo DIV + IDE en Rust)

Documento de arquitectura y hoja de ruta oficial para **Divyr**, un estudio de desarrollo de videojuegos 2D inspirado en **DIV Games Studio**, que combina un motor de ejecución en **Python (`pygame-ce`)** con un **IDE integrado nativo en Rust**.

* **Paquete Python (Runtime):** `divyr` (`import divyr`)
* **Binario del IDE (Rust):** `divyr-studio` (o `divyr-ide`)

---

## 1. Visión General y Principios de Diseño

El principio rector de **Divyr** es **desacoplar por completo el motor del IDE**:

* El **motor (`divyr` en Python)** debe ser completamente funcional desde línea de comandos, sin depender del IDE.
* El **IDE (`divyr-studio` en Rust)** actúa como entorno de producción: gestiona proyectos, código, gráficos (FPG), audio y lanza el motor como subproceso conectándose mediante IPC para depuración en vivo.
* Alcance estrictamente **2D** (sin Modo 7 ni Modo 8), priorizando la fluidez, la facilidad de uso y la filosofía clásica de **procesos independientes con `yield frame()`**.

---

## 2. Arquitectura del Sistema

| Componente | Tecnología Recomendada | Responsabilidad Principal |
| ----- | ----- | ----- |
| **Runtime / Motor 2D (`divyr`)** | Python 3.12+ y `pygame-ce` | Planificador de procesos (`yield frame()`), renderizado ordenado por `z`, colisiones, scroll 2D, entrada y audio. |
| **IDE Integrado (`divyr-studio`)** | Rust (`egui`/`eframe` **o** `Tauri 2`) | Editor de código, gestor de librerías gráficas (FPG), editor de pixel art, consola y depurador visual. |
| **Entorno Python** | `uv` (gestionado por el IDE) | Aislar dependencias y ejecutar el runtime de forma transparente sin configurar entornos virtuales a mano. |
| **Puente IDE ↔ Motor** | JSON-RPC sobre TCP local | Comandos de pausa/*frame-step*, envío de señales en vivo, inspección del árbol de procesos y telemetría de FPS. |

### Decisión Arquitectónica Clave para la UI en Rust

Antes de iniciar la Fase 3, elige uno de estos dos enfoques:

1. **100 % Rust Nativo (`egui` + `eframe` + `egui_dock`)**
   * *Ventajas:* Binario ligero, arranque instantáneo, paneles acoplables nativos y renderizado directo a 60 FPS ideal para el editor de pixel art y visores FPG.
   * *Retos:* Crear un editor de código avanzado (LSP, autocompletado, multicursor) requiere más trabajo manual.
2. **Híbrido con `Tauri 2` (Backend Rust + Frontend ligero)**
   * *Ventajas:* Rust gestiona archivos, procesos, empaquetado e IPC; la interfaz puede incrustar **Monaco Editor** (motor de VS Code con soporte completo para Python) y `<canvas>` HTML5 para el editor gráfico.
   * *Retos:* Dos stacks de UI (Rust + TypeScript/HTML) y mayor consumo de RAM que `egui`.

---

## 3. Estructura Recomendada del Monorepo

```text
divyr/
├── engine/                 # Paquete Python instalable (PyPI: divyr)
│   ├── divyr/
│   │   ├── __init__.py     # API pública (Process, frame, signal, run, etc.)
│   │   ├── process.py      # Clase Process y señales
│   │   ├── scheduler.py    # Planificador de corrutinas (yield frame)
│   │   ├── renderer.py     # Renderizado pygame-ce, caché LRU, Z-order
│   │   ├── collision.py    # Spatial hashing + pygame.mask
│   │   ├── fpg.py          # Cargador de paquetes gráficos y puntos de control
│   │   ├── scroll.py       # Planos de scroll, cámaras y paralaje
│   │   └── ipc.py          # Servidor TCP JSON-RPC para modo Debug
│   └── pyproject.toml
├── ide/                    # Workspace Cargo en Rust (divyr-studio)
│   ├── Cargo.toml
│   └── src/
├── protocol/               # Esquemas JSON del protocolo IPC Rust <-> Python
│   └── schema.json
├── examples/               # Juegos de prueba y validación
│   ├── shmup_demo/
│   └── platformer_demo/
└── README.md
```

---

## 4. Plan de Trabajo Detallado (26 Semanas)

### Fase 0: Especificación y Cimientos del Monorepo (Semanas 1–2)

*Objetivo:* Definir todos los contratos de datos antes de programar para evitar reescrituras.

* [ ] Inicializar el monorepo `divyr/` con Git, `engine/` (gestionado con `uv`) e `ide/` (workspace Cargo).
* [ ] Definir el manifiesto de proyecto (`divyr.toml` o `project.toml`): nombre, resolución lógica (ej. `320x240` o `640x360`), FPS objetivo, script principal y versión de Divyr.
* [ ] Diseñar el formato **"FPG moderno"** (`.dfpg` o carpeta con `atlas.json` + PNGs):
  * `id` numérico del gráfico y `alias` opcional.
  * Dimensiones y coordenadas de recorte (si usa *spritesheet*).
  * Lista de **puntos de control** (`control_points`: punto 0 = pivote central, puntos 1..N = disparo, pies, manos, etc.).
* [ ] Redactar el borrador inicial del protocolo IPC en `protocol/schema.json` (mensajes de pausa, paso a paso, listado de procesos y envío de señales).

### Fase 1: El Núcleo Estilo DIV en Python (Semanas 3–6)

*Objetivo:* Construir el paquete `divyr` ejecutable por terminal que capture la esencia de DIV.

* [ ] Crear la clase base `Process` con atributos clásicos: `x`, `y`, `z`, `graph`, `fpg`, `size`, `angle`, `alpha`, `flags` (espejo H/V), `priority`.
* [ ] Implementar jerarquías de procesos: `father`, `son`, `bigbro`, `smallbro`.
* [ ] Programar el planificador de corrutinas (*Scheduler*):
  * Ordenar procesos activos por `priority`.
  * Soportar `yield frame(porcentaje)` (ej. `100` = normal, `200` = salta 1 fotograma, `50` = ejecuta 2 pasos por fotograma).
* [ ] Implementar el sistema de señales `signal(proceso, tipo)`:
  * `S_KILL`, `S_SLEEP`, `S_FREEZE`, `S_WAKEUP`.
  * Variantes en cascada: `S_KILL_TREE`, `S_SLEEP_TREE`, `S_FREEZE_TREE`, `S_WAKEUP_TREE`.
* [ ] Configurar el bucle principal y renderizado en `pygame-ce`:
  * Ordenar los procesos visibles por `z` (de mayor a menor profundidad).
  * Implementar caché LRU para rotaciones y escalados (`rotozoom`) evitando recalcular superficies cada fotograma.
  * Integrar gestión de entrada (teclado, ratón y gamepad).
* [ ] **Hito de validación:** Ejecutar un minijuego desde la terminal con más de 50 procesos simultáneos (naves, disparos, explosiones) moviéndose y destruyéndose mediante `yield frame()` y `signal()`.

### Fase 2: Colisiones, Gráficos FPG y Scroll 2D (Semanas 7–10)

*Objetivo:* Completar todas las primitivas necesarias para juegos 2D comerciales o indies.

* [ ] Implementar `collision(TipoProceso)` en dos fases:
  * *Broad-phase:* *Spatial hashing* (rejilla espacial) para descartar rápido procesos lejanos.
  * *Narrow-phase:* Colisión *pixel-perfect* mediante `pygame.mask.from_surface`.
* [ ] Crear el cargador de FPG y la función `get_point(n)` que devuelva la posición real en pantalla de cualquier punto de control teniendo en cuenta `x`, `y`, `angle`, `size` y `flags`.
* [ ] Desarrollar el sistema de **Scroll 2D y Cámaras**:
  * Planos de fondo con paralaje y repetición infinita (*tiling*).
  * Seguimiento automático a un proceso (`camera.target = player`) con márgenes o suavizado.
  * Regiones de recorte (*clipping regions*) para HUD o pantalla partida.
* [ ] Añadir subsistema de audio (música en streaming + efectos de sonido con volumen/paneo) y textos dinámicos (`write()`) con fuentes TTF y bitmap.

### Fase 3: Cimientos de `divyr-studio` en Rust y Ejecución (Semanas 11–14)

*Objetivo:* Lograr el flujo completo de "editar código → pulsar Play → jugar y ver errores".

* [ ] Levantar la estructura principal de la ventana en Rust con paneles acoplables:
  * Explorador de archivos del proyecto.
  * Área central con pestañas.
  * Consola inferior.
  * Panel lateral de propiedades/inspector.
* [ ] Integrar el editor de código Python (resaltado de sintaxis, números de línea, guardado rápido y linting en segundo plano con `ruff` o `pyright`).
* [ ] Implementar el gestor de proyectos (crear proyecto nuevo desde plantilla, abrir existente y editar `divyr.toml`).
* [ ] Construir el orquestador de ejecución (**Play / Stop / Restart**):
  * Lanzar el runtime de `divyr` mediante `std::process::Command` usando `uv`.
  * Capturar `stdout` y `stderr` en tiempo real en la consola del IDE.
  * Parsear *tracebacks* de Python para hacerlos clicables (abrir archivo y saltar a la línea del error).

### Fase 4: Herramientas Visuales Integradas estilo DIV (Semanas 15–20)

*Objetivo:* Convertir `divyr-studio` en un estudio todo-en-uno para crear recursos sin salir de la aplicación.

* [ ] **Gestor de Librerías Gráficas (Editor FPG):**
  * Importar PNGs individuales o cortar *spritesheets* por rejilla.
  * Asignar IDs numéricos y alias.
  * Previsualizar animaciones cuadro a cuadro.
  * Editor visual de **puntos de control** haciendo clic sobre el sprite con zoom.
  * Recarga automática si el PNG se edita externamente (ej. en Aseprite).
* [ ] **Editor de Pixel Art básico integrado:**
  * Lienzo con zoom, cuadrícula y fondo de ajedrez para transparencias.
  * Herramientas esenciales: lápiz, goma, bote de pintura, línea, rectángulo y cuentagotas.
  * Selector de paleta y pila de *Undo / Redo*.
* [ ] **Visor de Audio:** Reproductor rápido de `.wav` y `.ogg` integrado en el explorador.
* [ ] **Editor de Niveles / Tilemaps básico:** Pintado sobre rejilla con exportación a JSON compatible con el sistema de scroll de la Fase 2.

### Fase 5: Depurador en Vivo e IPC Rust ↔ Python (Semanas 21–23)

*Objetivo:* Inspeccionar y manipular procesos en tiempo real mientras se ejecuta el juego.

* [ ] Implementar el servidor TCP JSON-RPC no bloqueante en el motor `divyr` (activo solo al lanzarse en modo Debug).
* [ ] Crear el cliente IPC asíncrono en `divyr-studio` (Rust).
* [ ] Construir el **Inspector de Procesos en Vivo**:
  * Árbol jerárquico de procesos activos en tiempo real.
  * Visualización en vivo de variables clave (`x, y, z, graph, size, angle, priority`).
* [ ] Añadir controles de depuración en la barra superior del IDE:
  * **Pausa** y **Avanzar 1 fotograma** (*frame-stepping*).
  * Gráfico en vivo de FPS y milisegundos de lógica vs. renderizado.
  * Botones en el inspector para enviar señales manuales (`S_KILL`, `S_FREEZE`, `S_WAKEUP`) al proceso seleccionado.

### Fase 6: Empaquetado y Validación con Juegos Reales (Semanas 24–26)

*Objetivo:* Cerrar el ciclo de producción y pulir la experiencia real de desarrollo.

* [ ] Implementar el asistente de **Exportación** desde `divyr-studio` para generar ejecutables autocontenidos (Linux / Windows) invocando **Nuitka** o **PyInstaller** bajo el capó.
* [ ] Desarrollar dos juegos completos usando exclusivamente **Divyr**:
  1. **Shoot'em up vertical:** Prueba de estrés para el *scheduler*, cientos de procesos simultáneos y colisiones *pixel-perfect*.
  2. **Plataformas 2D:** Validación de scroll, *tilemaps*, puntos de control (`get_point`), animaciones y señales de pausa/muerte.
* [ ] Corregir cuellos de botella detectados y redactar documentación de referencia de la API de `divyr`.

---

## 5. Buenas Prácticas y Claves de Rendimiento

* **Usa `pygame-ce` en lugar de `pygame`:** *Pygame Community Edition* mantiene la misma API, pero ofrece mejor rendimiento en SDL2 y soporte activo.
* **Caché de transformaciones:** Nunca ejecutes `pygame.transform.rotozoom` sin caché en cada fotograma. Indexa una caché LRU por `(fpg_id, graph_id, angle_redondeado, size, flags)`.
* **Reloj lógico fijo:** Mantén un *fixed timestep* (ej. 60 FPS lógicos) para que el comportamiento de `yield frame()` sea siempre determinista sin importar la frecuencia del monitor.
* **Editor gráfico minimalista primero:** No intentes clonar Aseprite en la Fase 4. Haz un editor ágil para prototipado rápido y prioriza la recarga en caliente (*hot-reload*) de archivos modificados externamente.