# Plan de Trabajo: Divyr (Motor 2D/3D estilo DIV + IDE en Rust)

Documento de arquitectura y hoja de ruta oficial para **Divyr**, un estudio de desarrollo de videojuegos inspirado en **DIV Games Studio**, que combina un motor de ejecución en **Python (sobre Raylib)** con un **IDE integrado nativo en Rust**.

* **Paquete Python (Runtime):** `divyr` (`import divyr`)
* **Binario del IDE (Rust):** `divyr-studio`

---

## 1. Visión General y Principios de Diseño

El principio rector de **Divyr** es **desacoplar por completo el motor del IDE**, manteniendo un único backend ligero capaz de cubrir desde pixel art 2D hasta 3D sencillo y estilo Modo 8:

* El **motor (`divyr` en Python)** es completamente funcional desde la línea de comandos, sin depender del IDE.
* El **IDE (`divyr-studio` en Rust)** actúa como centro de producción: gestiona proyectos, código, librerías gráficas (FPG), audio, mapas y lanza el motor como subproceso conectándose mediante IPC para depuración en vivo.
* **Filosofía clásica de DIV modernizada:** Procesos independientes con `yield frame()`, jerarquías padre-hijo, señales (`signal`), puntos de control y una API limpia que oculta la complejidad de la GPU, las físicas y los shaders.
* **Arquitectura incremental:** Primero consolidamos un núcleo 2D sólido y el IDE operativo; después añadimos iluminación, shaders, físicas opcionales y el modo 3D / Modo 8 sobre la misma base sin reescribir el motor.

---

## 2. Arquitectura del Sistema

| Componente | Tecnología Recomendada | Responsabilidad Principal |
| :--- | :--- | :--- |
| **Runtime / Motor (`divyr`)** | Python 3.12+ | Planificador de procesos (`yield frame()`), señales, jerarquías, *tweens*, *hit-stop* y API estilo DIV. |
| **Backend Gráfico, Audio y Entrada** | **Raylib (`pyray`)** | Renderizado 2D y 3D acelerado por GPU, `Camera2D`/`Camera3D`, `RenderTexture2D`, shaders GLSL, audio y entrada. |
| **Físicas (Módulos Opcionales)** | **`pymunk`** (2D) y **`rapier3d`** (3D) | Simulación de cuerpos rígidos, fricción, rebotes y *joints*, sincronizados automáticamente con `Process` / `Process3D`. |
| **IDE Integrado (`divyr-studio`)** | Rust (`egui`/`eframe` **o** `Tauri 2`) | Editor de código, gestor FPG (sprites, puntos de control y *hitboxes*), editor de pixel art, consola y depurador visual. |
| **Entorno Python** | `uv` (gestionado por el IDE) | Aislar dependencias y ejecutar el runtime de forma transparente sin configurar entornos virtuales a mano. |
| **Puente IDE ↔ Motor** | JSON-RPC sobre TCP local | Comandos de pausa/*frame-step*, envío de señales en vivo, inspección de procesos, métricas y capas de debug visual. |

### Decisión Arquitectónica Clave para la UI en Rust

Antes de iniciar la Fase 3, elige uno de estos dos enfoques:

1. **100 % Rust Nativo (`egui` + `eframe` + `egui_dock`)**
   * *Ventajas:* Binario ligero, arranque instantáneo, paneles acoplables nativos y renderizado directo a 60 FPS ideal para el editor de pixel art, visores FPG y edición de *hitboxes*.
   * *Retos:* Crear un editor de código avanzado (LSP, autocompletado, multicursor) requiere más trabajo manual.
2. **Híbrido con `Tauri 2` (Backend Rust + Frontend ligero)**
   * *Ventajas:* Rust gestiona archivos, procesos, empaquetado e IPC; la interfaz puede incrustar **Monaco Editor** (motor de VS Code con soporte completo para Python) y `<canvas>` HTML5 para el editor gráfico.
   * *Retos:* Dos stacks de UI (Rust + TypeScript/HTML) y mayor consumo de RAM que `egui`.

---

## 3. Estructura Recomendada del Monorepo

```text
divyr/
├── engine/                     # Paquete Python instalable (PyPI: divyr)
│   ├── divyr/
│   │   ├── __init__.py         # API pública (Process, Process3D, frame, signal, run...)
│   │   ├── process.py          # Clases Process, Process3D y sistema de señales
│   │   ├── scheduler.py        # Planificador de corrutinas (yield frame, hit-stop, tweens)
│   │   ├── backend/            # Capa de abstracción sobre Raylib
│   │   │   ├── raylib_2d.py    # Render 2D por GPU, Camera2D, RenderTexture2D, partículas
│   │   │   ├── raylib_3d.py    # Render 3D, Camera3D, modelos .glb/.obj, billboards (Modo 8)
│   │   │   └── shaders.py      # Presets GLSL (lightmap, bloom, CRT, hit-flash, niebla 3D)
│   │   ├── collision.py        # Spatial hashing, hitboxes, máscaras de bits y raycasts
│   │   ├── physics/            # Módulos opcionales de simulación física
│   │   │   ├── physics2d.py    # Integración con pymunk
│   │   │   └── physics3d.py    # Integración con rapier3d
│   │   ├── fpg.py              # Cargador de paquetes gráficos, puntos de control y normal maps
│   │   ├── scroll.py           # Planos de scroll 2D, paralaje y tilemaps
│   │   └── ipc.py              # Servidor TCP JSON-RPC para modo Debug y overlays
│   └── pyproject.toml
├── ide/                        # Workspace Cargo en Rust (divyr-studio)
│   ├── Cargo.toml
│   └── src/
├── protocol/                   # Esquemas JSON del protocolo IPC Rust <-> Python
│   └── schema.json
├── examples/                   # Juegos de prueba y validación
│   ├── shmup_demo/             # 2D arcade + partículas + bloom
│   ├── platformer_demo/        # 2D scroll + tilemaps + luces 2D + físicas
│   └── mode8_dungeon_demo/     # 3D sencillo / Modo 8 con billboards y niebla
└── README.md
```

---

## 4. Plan de Trabajo Detallado (32 Semanas)

### Fase 0: Especificación y Cimientos del Monorepo (Semanas 1–2)

*Objetivo:* Definir todos los contratos de datos antes de programar para evitar reescrituras.

* [ ] Inicializar el monorepo `divyr/` con Git, `engine/` (gestionado con `uv` + `raylib`) e `ide/` (workspace Cargo).
* [ ] Definir el manifiesto de proyecto (`divyr.toml`): nombre, resolución lógica (ej. `320x240`, `640x360` o `1280x720`), modo de escalado (*pixel-perfect* o fluido), FPS objetivo, script principal y módulos activos (2D, físicas, 3D).
* [ ] Diseñar el formato **"FPG moderno"** (`.dfpg` o carpeta con `atlas.json` + PNGs):
  * `id` numérico del gráfico y `alias` opcional.
  * Dimensiones y coordenadas de recorte (soporte para *spritesheets*).
  * Lista de **puntos de control** (`control_points`: punto 0 = pivote central, puntos 1..N = disparo, pies, manos, etc.).
  * Definición opcional de **`hitbox`** (rectángulo, círculo o polígono) para colisiones/físicas.
  * Referencia opcional a **`normal_map`** (`*_normal.png`) para iluminación 2D avanzada.
* [ ] Redactar el borrador inicial del protocolo IPC en `protocol/schema.json` (pausa, paso a paso, árbol de procesos, envío de señales y activación de capas de debug visual).

### Fase 1: El Núcleo Estilo DIV en Python sobre Raylib (Semanas 3–6)

*Objetivo:* Construir el paquete `divyr` ejecutable por terminal que capture la esencia de DIV con renderizado acelerado por GPU.

* [ ] Crear la clase base `Process` con atributos clásicos: `x`, `y`, `z`, `graph`, `fpg`, `size`, `angle`, `alpha`, `tint`, `flags` (espejo H/V), `priority`.
* [ ] Implementar jerarquías de procesos: `father`, `son`, `bigbro`, `smallbro`.
* [ ] Programar el planificador de corrutinas (*Scheduler*):
  * Ordenar procesos activos por `priority`.
  * Soportar `yield frame(porcentaje)` (`100` = normal, `200` = salta 1 fotograma, `50` = ejecuta 2 pasos por fotograma).
  * Añadir utilidades de *game feel* nativas en el planificador: **`hit_stop(frames)`** y **`yield from self.tween(...)`** con curvas de *easing*.
* [ ] Implementar el sistema de señales `signal(proceso, tipo)`:
  * `S_KILL`, `S_SLEEP`, `S_FREEZE`, `S_WAKEUP` y variantes en cascada (`*_TREE`).
* [ ] Construir el renderizador 2D sobre **Raylib (`pyray`)**:
  * Renderizado en `RenderTexture2D` a resolución lógica con escalado nítido a ventana completa.
  * Ordenación por `z` (de mayor a menor profundidad) y transformaciones (`angle`, `size`, `flags`) directamente en GPU mediante `draw_texture_pro`.
  * Gestión unificada de entrada (teclado, ratón y gamepad).
* [ ] **Hito de validación:** Ejecutar un minijuego desde terminal con más de 100 procesos simultáneos (naves rotando/escalando, disparos, explosiones) moviéndose y destruyéndose mediante `yield frame()` y `signal()`.

### Fase 2: Colisiones, FPG, Scroll 2D, Audio y Partículas (Semanas 7–10)

*Objetivo:* Completar todas las primitivas necesarias para juegos 2D ágiles y con buen acabado táctil.

* [ ] Implementar `collision(TipoProceso)` en dos fases:
  * *Broad-phase:* *Spatial hashing* (rejilla espacial) para descartar rápido procesos lejanos.
  * *Narrow-phase:* Colisiones rápidas por *hitbox* (AABB / círculo / orientada) y **modo *pixel-perfect* opcional** mediante máscaras de bits precalculadas al cargar el FPG.
* [ ] Crear el cargador de FPG (gestionando carga/descarga de texturas en VRAM) y `get_point(n)` devolviendo coordenadas reales en pantalla tras aplicar `x`, `y`, `angle`, `size` y `flags`.
* [ ] Desarrollar el sistema de **Scroll 2D y Cámaras** aprovechando `Camera2D` de Raylib:
  * Planos de fondo con paralaje y repetición infinita (*tiling*).
  * Seguimiento suavizado (`camera.target = player`), zoom, **camera shake** (`camera.shake()`) y regiones de recorte (*scissor mode*).
  * Cargador de mapas de tiles (JSON) con colisión arcade contra bloques sólidos.
* [ ] Implementar un **`ParticleEmitter`** ligero con *pool* de datos (chispas, humo, polvo) para dibujar miles de partículas sin saturar el *scheduler* con corrutinas.
* [ ] Añadir subsistema de audio con Raylib (música en streaming + efectos de sonido con variación de tono `pitch` y paneo dinámico) y textos dinámicos (`write()`).

### Fase 3: Cimientos de `divyr-studio` en Rust y Ejecución (Semanas 11–14)

*Objetivo:* Lograr el flujo completo de "editar código → pulsar Play → jugar y ver errores".

* [ ] Levantar la estructura principal de la ventana en Rust con paneles acoplables (explorador de proyecto, pestañas centrales, consola inferior e inspector lateral).
* [ ] Integrar el editor de código Python (resaltado de sintaxis, números de línea, guardado rápido y linting en segundo plano con `ruff` o `pyright`).
* [ ] Implementar el gestor de proyectos (crear proyecto nuevo desde plantillas 2D/3D, abrir existente y editar `divyr.toml` visualmente).
* [ ] Construir el orquestador de ejecución (**Play / Stop / Restart**):
  * Lanzar `divyr` mediante `std::process::Command` gestionado con `uv`.
  * Capturar `stdout` y `stderr` en tiempo real en la consola del IDE.
  * Convertir los *tracebacks* de Python en enlaces clicables hacia el archivo y línea del error.

### Fase 4: Herramientas Visuales Integradas estilo DIV (Semanas 15–20)

*Objetivo:* Convertir `divyr-studio` en un estudio todo-en-uno para crear y ajustar assets sin salir de la aplicación.

* [ ] **Gestor de Librerías Gráficas (Editor FPG):**
  * Importar PNGs individuales o cortar *spritesheets* por rejilla.
  * Asignar IDs numéricos, alias y asociar opcionalmente su *normal map*.
  * Previsualizar animaciones cuadro a cuadro.
  * Editor visual de **puntos de control** y **cajas de colisión (*hitboxes*)** haciendo clic/arrastrando sobre el sprite con zoom.
  * Recarga automática (*hot-reload*) si el PNG se edita externamente (ej. en Aseprite).
* [ ] **Editor de Pixel Art básico integrado:**
  * Lienzo con zoom, cuadrícula y fondo de ajedrez para transparencias.
  * Herramientas esenciales: lápiz, goma, bote de pintura, línea, rectángulo, cuentagotas, paletas y *Undo / Redo*.
* [ ] **Visor de Audio:** Reproductor rápido de `.wav` y `.ogg` integrado en el explorador.
* [ ] **Editor de Niveles / Tilemaps básico:** Pintado sobre rejilla con capas (fondo, colisiones, entidades) y exportación a JSON compatible con la Fase 2.

### Fase 5: Iluminación, Shaders *Preset* y Físicas 2D (Semanas 21–24)

*Objetivo:* Elevar drásticamente la calidad visual y las posibilidades mecánicas manteniendo una API simple en Python.

* [ ] **Iluminación 2D sobre `RenderTexture2D`:**
  * Sistema de *2D Lightmap* (luz ambiental + focos radiales con color, intensidad y parpadeo mezclados de forma aditiva/multiplicativa).
  * Soporte opcional de **Normal Maps** en pixel art mediante *fragment shader* para relieve dinámico.
* [ ] **Cadena de Post-Procesado y Shaders *Preset*:**
  * Efectos activables con una línea (`camera.add_effect(...)`): **Bloom / Glow**, **Filtro CRT / Scanlines**, **Viñeta** y **Aberración cromática**.
  * Efectos por proceso: **Hit-Flash** (`self.flash(frames=3)`), **Palette Swap** y soporte para shaders GLSL personalizados.
* [ ] **Módulo Opcional de Físicas 2D (`pymunk`):**
  * Integrar `self.enable_physics(shape, mass, friction, bounce)` en `Process`.
  * Sincronizar automáticamente la simulación de `pymunk` con `x`, `y`, `angle` en cada paso lógico y liberar cuerpos al destruir el proceso (`S_KILL`).
  * Exponer fuerzas, impulsos, sensores y *joints* básicos.

### Fase 6: Depurador en Vivo e IPC Rust ↔ Python (Semanas 25–27)

*Objetivo:* Inspeccionar, pausar y visualizar las entrañas del juego en tiempo real desde `divyr-studio`.

* [ ] Implementar el servidor TCP JSON-RPC no bloqueante en el motor `divyr` (activo solo al lanzarse en modo Debug).
* [ ] Crear el cliente IPC asíncrono en `divyr-studio` (Rust).
* [ ] Construir el **Inspector de Procesos en Vivo**:
  * Árbol jerárquico de procesos activos en tiempo real.
  * Visualización en vivo de variables clave (`x, y, z, graph/model, size, angle, priority`).
  * Envío manual de señales (`S_KILL`, `S_FREEZE`, `S_WAKEUP`) al proceso seleccionado.
* [ ] Añadir controles de ejecución y **Capas de Debug Visual**:
  * Botones de **Pausa**, **Avanzar 1 fotograma** (*frame-stepping*) y gráfico en vivo de FPS / tiempos de lógica vs. renderizado.
  * Interruptores en el IDE para pintar en vivo sobre el juego: *hitboxes*, cuerpos físicos (`pymunk`/`rapier3d`), radios de luces 2D y puntos de control.

### Fase 7: Modo 3D Sencillo / Modo 8 y Físicas 3D (Semanas 28–30)

*Objetivo:* Aprovechar la unificación de Raylib para soportar juegos 3D low-poly y *boomer shooters* estilo Modo 8 sobre la misma filosofía DIV.

* [ ] Crear la clase **`Process3D`** con atributos espaciales (`x`, `y`, `z`, `yaw`, `pitch`, `roll`, `scale`, `model`, `billboard`).
* [ ] Implementar **`Camera3D`** (modos primera persona, tercera persona y orbital) y mezcla limpia de **HUD 2D** de Divyr por encima de la escena 3D.
* [ ] Soporte de recursos 3D en Raylib:
  * Carga de modelos `.glb`/`.gltf`/`.obj` con texturas y animaciones básicas.
  * Primitivas geométricas y **Billboards 2D en espacio 3D** (usando gráficos de un FPG clásico para replicar el estilo **Modo 8**).
* [ ] Iluminación y atmósfera 3D:
  * Shader base de iluminación 3D (luz direccional + luces puntuales).
  * **Niebla por distancia (*Distance Fog*)** y opción de **Cel-Shading** estilizado.
* [ ] Colisiones 3D y físicas opcionales:
  * Colisiones arcade 3D (cajas AABB, esferas y *raycasts* de Raylib).
  * Integración opcional de **`rapier3d`** (escrito en Rust con bindings Python) detrás de `self.enable_physics_3d(...)`.

### Fase 8: Empaquetado y Validación con Juegos Reales (Semanas 31–32)

*Objetivo:* Cerrar el ciclo de producción generando ejecutables listos para distribuir y validando el motor en condiciones reales.

* [ ] Implementar el asistente de **Exportación** desde `divyr-studio` para generar ejecutables autocontenidos (Linux / Windows) invocando **Nuitka** o **PyInstaller** bajo el capó (incluyendo la librería compartida de Raylib y los assets).
* [ ] Desarrollar tres juegos pequeños pero completos usando exclusivamente **Divyr**:
  1. **Shoot'em up vertical 2D:** Estrés del *scheduler*, cientos de procesos simultáneos, partículas y *bloom*.
  2. **Plataformas / Aventura 2D:** Validación de scroll, *tilemaps*, *lightmap* 2D, `get_point()` y físicas `pymunk`.
  3. **Mazmorra estilo Modo 8 / 3D Low-Poly:** Validación de `Process3D`, *billboards* FPG, niebla 3D, *raycasts* y HUD 2D superpuesto.
* [ ] Corregir cuellos de botella detectados y publicar documentación de referencia de la API de `divyr`.

---

## 5. Buenas Prácticas y Claves de Rendimiento

* **Reloj lógico fijo (*Fixed Timestep*):** Mantén una cadencia lógica estable (ej. 60 FPS) para que `yield frame()`, las físicas (`pymunk`/`rapier3d`) y las grabaciones/depuración paso a paso sean deterministas sin importar los Hz del monitor.
* **Desacopla el backend desde el día 1:** Aunque Raylib sea nuestro backend único, mantén sus llamadas aisladas en `divyr/backend/`. El resto del motor y los juegos jamás deben importar `pyray` directamente.
* **No abuses de corrutinas para partículas masivas:** Usa procesos `yield frame()` para entidades con lógica propia (enemigos, balas, jugadores, jefes) y delega efectos masivos de polvo/chispas al `ParticleEmitter` nativo.
* **Editor gráfico minimalista primero:** En la Fase 4 prioriza un editor ágil para prototipado rápido y un *hot-reload* impecable para quienes prefieran dibujar sprites en Aseprite o modelar en Blender/Blockbench.