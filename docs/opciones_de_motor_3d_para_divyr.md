# Opciones de Motor 3D (Backend) para Divyr en Python

Este documento analiza cómo incorporar un **modo 3D sencillo** (o un equivalente moderno al **Modo 8** de DIV Games Studio) dentro de **Divyr**, manteniendo el código de los juegos 100 % en **Python** con procesos y `yield frame()`.

---

## 1. Aclaración rápida: Modo 8 de DIV vs. 3D Sencillo Moderno

* **Qué era el Modo 8 en DIV 2:** No era un motor 3D poligonal completo, sino un motor 2.5D/3D estilo *Doom* o *Duke Nukem 3D* (Build Engine): mapas de sectores 2D con alturas de suelo/techo, paredes texturizadas y enemigos/objetos que eran en realidad **sprites 2D orientados siempre hacia la cámara** (*billboards*).
* **Qué conviene hoy en día:** Implementar hoy un motor *software* clásico tipo Modo 8 desde cero es mucho más laborioso que usar un **backend 3D real por GPU**. Con un motor 3D moderno puedes hacer:
  * **3D sencillo real:** Cubos, terrenos, modelos `.glb`/`.obj` estilo PS1/low-poly.
  * **Modo 8 retro (opcional):** Exactamente la misma estética *boomer shooter* simplemente usando geometría básica para el nivel y sprites 2D tipo *billboard* para los procesos.

---

## 2. ¿Cómo encaja un Proceso estilo DIV en 3D?

La gran ventaja de la arquitectura de **Divyr** es que el concepto de proceso con `yield frame()` se traduce de forma natural a 3D sin romper el diseño del motor. Solo necesitas ampliar los atributos espaciales del proceso:

```python
class Enemigo3D(Process3D):
    def main(self):
        self.model = "robot.glb"   # Modelo 3D (o self.billboard = "enemigo.png" estilo Modo 8)
        self.x, self.y, self.z = 0.0, 1.0, -10.0
        self.yaw = 0.0             # Rotación horizontal

        while True:
            self.z += 0.05
            self.yaw += 1.5
            if self.collision(Disparo3D):
                break
            yield self.frame()
```

Lo único que cambia por debajo es **quién dibuja** esos procesos en pantalla y **quién controla el bucle principal**.

---

## 3. Las 5 Mejores Opciones de Backend 3D desde Python

### Opción A: `Raylib` (`raylib` / `pyray`) — *La más equilibrada y directa*

**Raylib** es una librería de videojuegos escrita en C, muy ligera, rápida y con *bindings* oficiales/maduros para Python (`pip install raylib`).

* **Por qué encaja genial con Divyr:** Es una librería **imperativa** (como Pygame). **No te impone su propio bucle ni su arquitectura ECS.** Tu planificador de Python sigue teniendo el control absoluto y en cada fotograma simplemente llama a Raylib para dibujar tus procesos.
* **Qué trae de serie para 3D:** Cámaras 3D (primera persona, tercera persona, libre), primitivas (cubos, planos, cilindros), carga de modelos `.obj`/`.glb`/`.gltf` con animaciones, **billboards 2D en espacio 3D** (perfecto para un Modo 8), colisiones básicas (cajas AABB, esferas, rayos) y shaders.
* **La gran ventaja arquitectónica (Motor Unificado):** Raylib hace **2D y 3D en la misma ventana** con aceleración por GPU. Si usas Raylib, **no necesitas mantener Pygame para 2D y otro motor aparte para 3D**: el mismo backend renderiza sprites 2D, mundos 3D y HUDs 2D encima del 3D.
* **Inconvenientes:** No trae motor de físicas 3D avanzado ni iluminación PBR compleja fuera de la caja (aunque para juegos 3D sencillos o estilo retro sobra, y siempre puedes añadir shaders).

---

### Opción B: `PyBevy` (Bevy en Rust desde Python) — *Tu idea de Bevy, ya posible*

Tenías muy buen instinto al pensar en **Bevy**. Aunque Bevy está escrito en Rust y pensado originalmente para Rust, existe **`PyBevy`** (`pip install pybevy`), un proyecto comunitario construido con **PyO3** que expone el motor y el renderizador de Bevy directamente a Python (3.12+).

* **Ventajas:**
  * Renderizado moderno de altísima calidad (PBR, sombras en cascada, niebla volumétrica, *bloom*, glTF).
  * Escrito en **Rust**, con soporte incluso para incrustar sistemas Python dentro de una app Rust (`PyBevyPlugin`), lo que abre sinergias interesantes con `divyr-studio`.
  * Incluye *hot-reload* rápido y soporte 2D + 3D.
* **Inconvenientes importantes para Divyr:**
  * **Choque de arquitecturas:** Bevy es estrictamente **ECS (Entity-Component-System)** y adueña el bucle principal. Para usar el estilo DIV (`Process` + `yield frame()`), tendrías que construir un puente (*bridge*): ejecutar el *scheduler* de Divyr dentro de un sistema `Update` de Bevy y sincronizar manualmente cada `Process` de Python con su `Entity` + `Transform` en Bevy.
  * **Madurez:** Está en fase **Beta** (la API evoluciona con cambios que rompen compatibilidad) y no incluye motor de físicas integrado.

---

### Opción C: `Panda3D` (o `Ursina`) — *El veterano 3D nativo de Python*

**Panda3D** es un motor 3D completo con núcleo en C++ y API nativa de primera clase en Python. **Ursina** es un *wrapper* simplificado construido encima de Panda3D.

* **Ventajas:**
  * Muy maduro, estable y con todo incluido: grafo de escena, animaciones esqueléticas, iluminación, sombras, audio 3D y **sistema propio de colisiones 3D / raycasting** (además de integración con físicas Bullet).
  * Si usas **Panda3D directamente** (mejor que Ursina, porque Divyr *ya es* tu capa amigable), puedes enganchar el *scheduler* de `yield frame()` como una tarea en su `taskMgr` y sincronizar cada proceso con un `NodePath`.
* **Inconvenientes:**
  * Su flujo de trabajo y su API se sienten más pesados y antiguos que Raylib o Bevy.
  * Al igual que Bevy, posee su propio bucle principal y grafo de escena retenido, lo que te obliga a sincronizar estados entre tus procesos de Divyr y los nodos de Panda3D.

---

### Opción D: Backend propio en Rust (`wgpu` / `three-d` / `Bevy`) con `PyO3` — *Máxima sinergia a largo plazo*

Dado que ya vas a programar el IDE (`divyr-studio`) en **Rust**, otra opción es crear un módulo nativo en Rust compilado para Python usando **PyO3 + Maturin** (por ejemplo `divyr_core`).

* **Ventajas:**
  * Expones exactamente la API imperativa que Divyr necesita (sin pelearte con el ECS de Bevy ni con las limitaciones de Pygame).
  * Puedes reutilizar el mismo código de renderizado Rust tanto en el **runtime del juego** como en las **vistas previas del IDE**.
* **Inconvenientes:**
  * Escribir un renderizador 3D propio sobre `wgpu` multiplica drásticamente la complejidad del proyecto y te alejará meses de hacer juegos. Solo es recomendable para una futura versión **Divyr 2.0**, no para empezar.

---

### Opción E: `Pygame-ce` + `ModernGL` — *Descartable para empezar*

Pygame permite abrir un contexto OpenGL y delegar el dibujado 3D a `ModernGL`.

* **Por qué evitarla:** Es demasiado bajo nivel. Tendrías que programar a mano shaders GLSL, matrices de proyección, iluminación, carga de modelos 3D y colisiones. Es ideal para aprender gráficos por ordenador, pero mala opción si tu objetivo es tener un motor 3D sencillo y productivo.

---

## 4. Tabla Comparativa Rápida

| Backend | Lenguaje del núcleo | Encaje con `yield frame()` | ¿Unifica 2D + 3D? | Dificultad de integración | Estado / Madurez |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Raylib (`pyray`)** | C | **Excelente** (imperativo) | **Sí** (muy limpio) | **Baja** | Muy maduro |
| **PyBevy** | Rust | **Media** (puente ECS) | **Sí** | **Media / Alta** | Beta (en evolución) |
| **Panda3D** | C++ | **Media** (grafo de escena) | Sí (2D más tosco) | **Media** | Muy maduro |
| **Rust propio (PyO3)** | Rust | **Excelente** (a medida) | **Sí** | **Muy Alta** | Depende de ti |
| **Pygame + ModernGL** | C / GLSL | Bueno | Parcial (complejo) | **Alta** | Maduro (bajo nivel) |

---

## 5. Recomendación Arquitectónica para Divyr

Antes de mezclar dos motores distintos (Pygame para 2D + otro motor para 3D), ten en cuenta un punto clave: **mantener dos backends separados duplica todo el trabajo** (gestión de ventanas, teclado/mando, audio, carga de texturas y el puente IPC con el IDE en Rust).

Por eso, tus dos mejores caminos según el tipo de 3D que busques son:

1. **Si quieres un 3D sencillo, estilo retro/low-poly o Modo 8 (sprites en mundos 3D) con mínima fricción:**
   * **Sustituye `pygame-ce` por `Raylib` (`pyray`) como backend único de Divyr.**
   * Ganarás 2D acelerado por GPU (adiós a los problemas de rendimiento de `rotozoom` en Pygame), **3D sencillo listo para usar** en la misma ventana, soporte nativo de *billboards* y shaders, y mantendrás tu bucle `yield frame()` limpio al 100 %.
2. **Si buscas un 3D moderno con iluminación PBR y te ilusiona el ecosistema Rust de extremo a extremo:**
   * Haz primero una prueba de concepto pequeña con **`PyBevy`** para comprobar si te resulta cómodo mantener la capa puente entre tus procesos `yield frame()` y el ECS de Bevy (asumiendo que su API aún está en beta).
   * Como alternativa más estable si `PyBevy` te resulta inmaduro, usa **Panda3D** exclusivamente como backend del modo 3D (o backend único).

> **Consejo práctico para el plan de trabajo:** Diseña el motor `divyr` con una interfaz interna `Backend` desacoplada (métodos como `draw_sprite`, `draw_model`, `draw_billboard`, `poll_input`). Así el núcleo de procesos (`Process`, `Scheduler`, `signal`) no depende nunca directamente de Pygame, Raylib o PyBevy, y podrás cambiar o añadir el backend 3D sin reescribir el motor.