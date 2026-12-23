# Análisis de Herramientas de Audio para Divyr (Referencia: Unity3D)

Este documento evalúa qué capacidades avanzadas de audio presentes en motores como **Unity3D** aportan mayor valor a **Divyr** (motor 2D en Python/`pygame-ce` + IDE nativo en Rust `divyr-studio`), cómo adaptarlas de forma pragmática a la filosofía de procesos de DIV, qué backend de audio conviene utilizar en cada etapa y qué hoja de ruta seguir.

---

## 1. Estado Actual de Divyr vs. Unity3D

| Capacidad | Divyr (Actual) | Unity3D | Brecha / Oportunidad en Divyr 2D |
| :--- | :--- | :--- | :--- |
| **Reproducción de SFX y Música** | `load_sound`, `play_sound(volume, pan, loops)`, `play_music`, `stop_music` vía `pygame.mixer`. | `AudioSource` + `AudioClip` con múltiples canales, *pitch*, prioridad y *loop* preciso. | Sólida base; falta control de *pitch* en tiempo real y *intro + loop* sin cortes. |
| **Audio Mixer (Buses y Snapshots)** | No existe (volumen individual por sonido/música). | `AudioMixer` jerárquico (`Master` → `Music`/`SFX`/`UI`), *Snapshots*, *Mute/Solo*, *Ducking*. | **Muy alto valor**: imprescindible para menús de opciones, pausas y balanceo en vivo. |
| **Audio Espacial** | Paneo manual (`pan: -1.0..1.0`) calculado por el usuario. | `AudioListener` + espacialización 3D/2D con curvas de atenuación (*rolloff*). | **Alto valor en 2D**: automatizar atenuación y paneo usando `Camera` y `Process.x, y`. |
| **Variaciones / Aleatorización** | Manual en código del juego. | `AudioRandomContainer` (lista de clips, *pitch/volume jitter*, evitar repetición). | **Muy alto valor**: evita fatiga auditiva en pasos, disparos y monedas con cero código repetitivo. |
| **Música Dinámica** | Una sola pista en streaming (`pygame.mixer.music`). | Múltiples `AudioSource` sincronizados (`PlayScheduled`), *crossfades*, *stems* verticales. | **Alto valor**: *crossfade* entre niveles y capas adaptativas (exploración → combate). |
| **Efectos DSP en Tiempo Real** | Ninguno (limitación de `pygame.mixer` / SDL_mixer). | `LowPass`, `HighPass`, `Reverb`, `Echo`, `Compressor`, `Distortion` por bus o fuente. | **Valor medio-alto**: filtro paso bajo en pausa/agua y limitador en `Master` para evitar *clipping*. |
| **Creación / Edición en el IDE** | Visor de audio con *waveform* (`audio.rs`) + Sintetizador SFX Retro (`sfx_synth.rs`). | Vista previa de clips y edición de importación (sin sintetizador retro nativo). | **Ventaja diferenciadora de Divyr**: ampliar con *trim/fade/normalize* y editor visual de `SoundBank` / `Mixer`. |
| **Depuración y Perfilado** | Inspector de procesos y telemetría FPS/ms vía IPC. | Audio Profiler (voces activas, uso de DSP, niveles dB en tiempo real). | **Fácil de integrar**: extender `protocol/schema.json` con telemetría de canales y VU-meters. |

---

## 2. Herramientas de Alto Valor Adaptables a Divyr 2D

### 2.1 Audio Mixer por Buses y Snapshots
Inspirado en el `AudioMixer` de Unity, pero definido en un contrato ligero `assets/audio_mixer.json` (editable visualmente en `divyr-studio`):

- **Jerarquía de buses:** `Master` → `Music`, `SFX`, `Ambient`, `UI` (con volumen en dB o `0.0..1.0`, `mute`, `solo` y límite máximo de voces simultáneas por bus).
- **Snapshots:** Estados guardados con interpolación suave (*fade* en ms):
  - `Gameplay`: todos los buses al 100%.
  - `Paused`: `SFX` atenuado (-12 dB), `Music` atenuada o filtrada (*low-pass*).
  - `Dialogue` / `BossIntro`: *ducking* automático de `Music` cuando entra un sonido en el bus `Voice`/`UI`.
- **API estilo DIV:**
  ```python
  divyr.set_bus_volume("music", 0.5)
  divyr.transition_snapshot("Paused", duration_ms=250)
  divyr.play_sound(sfx_laser, bus="sfx")
  ```

### 2.2 Audio Espacial 2D Nativo (Integrado con `Process` y `Camera`)
En lugar de la complejidad 3D de Unity (Doppler, HRTF, conos 3D), en 2D basta un modelo claro y rápido ligado al árbol de procesos:

- **Listener 2D:** Por defecto, el centro de la `Camera` activa del `Scroll` (o un `Process` asignado como `audio_listener = jugador`).
- **Atenuación y paneo automáticos:**
  - `min_dist`: distancia por debajo de la cual suena al 100%.
  - `max_dist`: distancia a partir de la cual se silencia (y ni siquiera consume un canal del mezclador).
  - `pan`: calculado suavemente desde `(proc.x - listener_x) / pan_range`, acotado a `[-0.85, 0.85]` para evitar paneo extremo molesto con auriculares.
- **API estilo DIV:**
  ```python
  self.play_sound_2d(sfx_explosion, max_dist=260, bus="sfx")
  ```

### 2.3 SoundBanks / Contenedores de Variaciones (estilo `AudioRandomContainer`)
En juegos arcade (*shmup*, plataformas) repetir el mismo `.wav` 20 veces por segundo produce fatiga auditiva y saturación:

- **Archivo `.soundbank.json`:** Agrupa varios `.wav` (ej. `step_1.wav`, `step_2.wav`, `step_3.wav`), estrategia de selección (`random_no_repeat`, `round_robin`, `weighted`), rango de volumen (`[0.85, 1.0]`), rango de pitch (`[0.92, 1.08]`) y **polifonía / cooldown mínimo** (ej. `cooldown_ms: 40`, `max_voices: 3` para que 15 balas simultáneas no saturen la mezcla).
- Editable en `divyr-studio` con botón de prueba repetida para ajustar el "tacto" sonoro al instante.

### 2.4 Música Dinámica y Transiciones
- **Crossfade entre pistas:** Cambiar de tema de nivel a tema de jefe sin cortes abruptos (requiere reproducir 2 *streams* simultáneos durante la transición).
- **Intro + Loop exacto:** Definir `intro.ogg` + `loop.ogg` (o un `loop_start_sample` en metadatos) para música de videojuegos clásica sin pausas audibles.
- **Capas verticales (*stems*):** Varias pistas sincronizadas (ej. `base.ogg` + `percusion.ogg` + `melodia_boss.ogg`) cuyo volumen se modula dinámicamente según el estado del juego (`divyr.set_music_layer("percusion", 1.0, fade_ms=400)`).

### 2.5 Efectos DSP y Diseño Sonoro
- **DSP esenciales en 2D:**
  1. **Limitador / Soft-clipper en `Master`** (evita distorsión digital cuando coinciden muchas explosiones).
  2. **Filtro Paso Bajo (*Low-Pass*)** por bus (efecto instantáneo de pausa, cámara lenta o bajo el agua).
  3. **Reverb / Eco ligero** (cuevas, túneles, impactos críticos).
- **Herramientas creativas en `divyr-studio`:**
  - **Sintetizador SFX Retro** (`sfx_synth.rs`, ya integrado): base ideal para evolucionar hacia *presets* combinables y exportación directa a `SoundBank`.
  - **Editor ligero de onda (`.wav`):** Recorte (*trim* de silencios al inicio/fin), normalización a -1 dB, *fade-in / fade-out* y ajuste de velocidad/*pitch* destructivo (útil incluso con `pygame.mixer`).

### 2.6 Herramientas de Audio en `divyr-studio` (Integración IPC)
Aprovechando el puente JSON-RPC 2.0 (`protocol/schema.json`):

- **Panel Visual de Audio Mixer:** *Faders* verticales por bus, botones `M` (Mute) / `S` (Solo), selector de *Snapshots* y **VU-meters en tiempo real** mientras el juego corre en modo Debug.
- **Inspector de Canales Activos:** Lista de voces sonando en el fotograma actual (archivo, bus, volumen efectivo, paneo, proceso emisor) dentro del depurador en vivo.
- **Ajuste en caliente (*Live Tuning*):** Mover un *fader* o cambiar un parámetro de `SoundBank` en el IDE envía un comando RPC (`set_bus_volume`, `trigger_snapshot`) al motor en ejecución y guarda los cambios en `audio_mixer.json`.

---

## 3. Evaluación Técnica de Backends de Audio

| Backend | Capacidades Clave | Pros para Divyr | Contras / Limitaciones | Empaquetado (PyInstaller / `.deb`) |
| :--- | :--- | :--- | :--- | :--- |
| **1. `pygame.mixer` (SDL_mixer) — Actual** | Canales SFX, 1 pista de música, volumen estéreo (`set_volume(L, R)`). | Cero dependencias nuevas (ya incluido en `pygame-ce`), 100% estable en Linux/Windows, fallback *headless* trivial. | Solo 1 pista de `music` (sin *crossfade* nativo), sin *pitch shifting* en vivo, sin filtros DSP en tiempo real ni VU-meters por bus. | Excelente (ya funciona sin coste extra). |
| **2. `pygame.mixer` + `numpy`/`sndarray` (Híbrido)** | Todo lo anterior + generación/pre-procesado de variantes de *pitch* y *fade* al cargar. | Permite *SoundBanks* con *pitch jitter*, buses lógicos, *cooldown*, espacialización 2D y *crossfade* usando canales SFX para música corta. | El *pitch* se precalcula al cargar (consume algo más de RAM) y sigue sin ofrecer filtros DSP en tiempo real (ej. *low-pass* dinámico en pausa). | Bueno (`numpy` añade ~25–35 MB al ejecutable; opcional con fallback en Python puro). |
| **3. `pyminiaudio` (`miniaudio` C)** | Mezclador propio por *callback* PCM, múltiples *streams*, filtros DSP y análisis de picos (VU-meters). | Muy ligero (1 biblioteca C sin dependencias externas), baja latencia, control total del búfer de mezcla. | Requiere implementar el grafo de mezcla y DSP en Python/C (riesgo de *underruns* por el GIL de Python si se procesa audio pesado en Python). | Muy bueno (binario nativo pequeño). |
| **4. Motor Rust (`kira` o `rodio`) vía `PyO3`** | Buses nativos, *tweens* suaves, *pitch* en tiempo real, filtros DSP (`LowPass`, `Reverb`), *intro+loop* exacto, *stems* sincronizados, VU-meters. | **Cero contención con el GIL** (mezcla en hilo nativo Rust), latencia profesional, y **el mismo motor puede usarse dentro de `divyr-studio`** para previsualización exacta. | Añade una extensión compilada Rust↔Python (`maturin`/`PyO3`) a la cadena de compilación y empaquetado multiplataforma. | Medio (requiere compilar wheel nativo por plataforma/arquitectura, manejable en CI). |

### Recomendación de Backend
- **Corto y medio plazo:** Mantener **`pygame.mixer`** como backend por defecto (cero fricción de instalación y empaquetado), implementando encima la capa lógica de **Buses, Snapshots, Espacialización 2D, SoundBanks y Cooldowns** en `engine/divyr/audio.py` (con *pitch* pre-renderizado ligero al cargar usando `array`/Python o `pygame.sndarray`).
- **Largo plazo (cuando se requiera DSP en tiempo real y música por *stems*):** Introducir un backend opcional en Rust basado en **`kira`** (vía `PyO3`) manteniendo exactamente la misma API pública en `divyr`, de forma que el juego no tenga que cambiar ni una línea de código al activar el backend avanzado.

---

## 4. Hoja de Ruta Recomendada (Impacto vs. Esfuerzo)

### Fase A — Alto Impacto, Bajo Esfuerzo (sobre `pygame.mixer` actual)
1. **Buses lógicos y Snapshots** en `engine/divyr/audio.py` (`Master`, `Music`, `SFX`, `UI`, `audio_mixer.json`, transiciones suaves de volumen).
2. **Audio Espacial 2D** (`play_sound_2d` ligado a `Process.x, y` y `Camera` con `min_dist`, `max_dist` y paneo automático).
3. **SoundBanks básicos** (`.soundbank.json` con lista de `.wav`, `random_no_repeat`, variación de volumen, `cooldown_ms` y `max_voices`).
4. **Editor rápido de onda en `divyr-studio`**: añadir *Trim*, *Normalize* y *Fade In/Out* sobre `ide/src/editors/audio.rs` junto al sintetizador `sfx_synth.rs`.

### Fase B — Integración IDE ↔ Motor en Vivo (IPC + Diseño Sonoro)
1. **Extensión de `protocol/schema.json`:** Añadir métodos `get_audio_state` (buses, volúmenes, voces activas) y `set_audio_bus` (volumen, mute, solo, snapshot).
2. **Panel Audio Mixer en `divyr-studio`:** Faders en vivo, botones Mute/Solo, selector de Snapshots y monitor de voces activas durante sesiones de depuración.
3. **Editor visual de `SoundBank`** en `divyr-studio` con arrastrar/soltar `.wav`, ajuste de *cooldown* y botón de prueba rápida.
4. **Música con *crossfade* e *intro + loop*** (gestionando dos canales/streams con transición de volumen).

### Fase C — Audio Profesional con DSP en Tiempo Real (Backend Rust `kira`)
1. **Crate compartido `divyr-audio` en Rust (`kira`):** Grafo de buses reales, filtros DSP en tiempo real (`LowPass`, `Reverb`, `Compressor`/`Limiter`), *pitch* dinámico, *stems* musicales sincronizados por *clock* y VU-meters RMS/Peak reales.
2. **Binding Python (`PyO3`)** conectable como backend de `AudioManager` con fallback automático a `pygame.mixer` si no está disponible.
3. **Reproducción nativa en `divyr-studio`:** Sustituir `paplay`/`aplay` en `audio.rs` y `sfx_synth.rs` por `divyr-audio` para reproducción instantánea multiplataforma (Linux/Windows/macOS) y VU-meters reales en el IDE.
