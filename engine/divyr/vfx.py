"""VFX, Post-Processing stack, ParticleEmitter with pooling, Hit-Stop, Camera Shake, and Tweens."""

from __future__ import annotations

import math
import random
from dataclasses import dataclass, field
from typing import Any, Callable, Generator, Iterable

from .process import FrameYield, frame

# ---- Easing Functions (t in [0.0, 1.0]) ----


def ease_linear(t: float) -> float:
    return t


def ease_in_quad(t: float) -> float:
    return t * t


def ease_out_quad(t: float) -> float:
    return 1.0 - (1.0 - t) * (1.0 - t)


def ease_in_out_quad(t: float) -> float:
    return 2.0 * t * t if t < 0.5 else 1.0 - ((-2.0 * t + 2.0) ** 2) / 2.0


def ease_in_cubic(t: float) -> float:
    return t * t * t


def ease_out_cubic(t: float) -> float:
    return 1.0 - ((1.0 - t) ** 3)


def ease_out_back(t: float) -> float:
    c1 = 1.70158
    c3 = c1 + 1.0
    return 1.0 + c3 * ((t - 1.0) ** 3) + c1 * ((t - 1.0) ** 2)


def ease_out_bounce(t: float) -> float:
    n1 = 7.5625
    d1 = 2.75
    if t < 1.0 / d1:
        return n1 * t * t
    if t < 2.0 / d1:
        t -= 1.5 / d1
        return n1 * t * t + 0.75
    if t < 2.5 / d1:
        t -= 2.25 / d1
        return n1 * t * t + 0.9375
    t -= 2.625 / d1
    return n1 * t * t + 0.984375


EASING_FUNCTIONS: dict[str, Callable[[float], float]] = {
    "linear": ease_linear,
    "ease_in_quad": ease_in_quad,
    "ease_out_quad": ease_out_quad,
    "ease_in_out_quad": ease_in_out_quad,
    "ease_in_cubic": ease_in_cubic,
    "ease_out_cubic": ease_out_cubic,
    "ease_out_back": ease_out_back,
    "ease_out_bounce": ease_out_bounce,
}


def resolve_easing(ease: str | Callable[[float], float]) -> Callable[[float], float]:
    if callable(ease):
        return ease
    fn = EASING_FUNCTIONS.get(str(ease).strip().lower())
    if fn is None:
        raise ValueError(f"Unknown easing function: {ease!r}. Valid: {sorted(EASING_FUNCTIONS)}")
    return fn


def tween(
    target: Any,
    attr: str,
    end_value: float | tuple[float, ...],
    duration_frames: int,
    *,
    ease: str | Callable[[float], float] = "ease_out_quad",
) -> Generator[FrameYield, None, None]:
    """Coroutine generator interpolating `getattr(target, attr)` over `duration_frames`.

    Designed to be composed cleanly inside any `Process.main()` with `yield from`:
        `yield from tween(self, "x", 200.0, 30, ease="ease_out_back")`
    """
    ease_fn = resolve_easing(ease)
    start_val = getattr(target, attr)
    steps = max(1, int(duration_frames))
    is_seq = isinstance(end_value, (tuple, list)) and isinstance(start_val, (tuple, list))

    for step in range(1, steps + 1):
        t = step / float(steps)
        k = ease_fn(t)
        if is_seq:
            interp = tuple(
                float(s) + (float(e) - float(s)) * k
                for s, e in zip(start_val, end_value)
            )
            setattr(target, attr, interp if isinstance(start_val, tuple) else list(interp))
        else:
            val = float(start_val) + (float(end_value) - float(start_val)) * k  # type: ignore[arg-type]
            setattr(target, attr, val)
        yield frame()


# ---- Camera Shake ----


@dataclass(slots=True)
class CameraShakeState:
    """Decaying screen/camera shake state reusable by both 2D `Camera` and `Camera3D`."""

    intensity: float = 0.0
    remaining_frames: int = 0
    decay: float = 0.9
    offset_x: float = 0.0
    offset_y: float = 0.0
    offset_z: float = 0.0

    def trigger(self, intensity: float, duration_frames: int, decay: float = 0.9) -> None:
        self.intensity = max(self.intensity, abs(float(intensity)))
        self.remaining_frames = max(self.remaining_frames, max(1, int(duration_frames)))
        self.decay = max(0.0, min(1.0, float(decay)))

    def update(self) -> tuple[float, float, float]:
        if self.remaining_frames <= 0 or self.intensity <= 1e-4:
            self.remaining_frames = 0
            self.intensity = 0.0
            self.offset_x = 0.0
            self.offset_y = 0.0
            self.offset_z = 0.0
            return (0.0, 0.0, 0.0)

        mag = self.intensity
        self.offset_x = random.uniform(-mag, mag)
        self.offset_y = random.uniform(-mag, mag)
        self.offset_z = random.uniform(-mag, mag)
        self.remaining_frames -= 1
        self.intensity *= self.decay
        if self.remaining_frames <= 0:
            self.intensity = 0.0
        return (self.offset_x, self.offset_y, self.offset_z)

    @property
    def active(self) -> bool:
        return self.remaining_frames > 0 and self.intensity > 1e-4


# ---- Post-Processing Stack ----

POST_EFFECT_SHADERS: dict[str, str] = {
    "bloom": "bloom.fs",
    "crt": "crt.fs",
    "vignette": "vignette.fs",
    "chromatic_aberration": "chromatic_aberration.fs",
    "cel_shading": "cel_shading.fs",
    "dof": "dof.fs",
}


@dataclass
class PostEffectEntry:
    """Single active post-processing pass with optional shader uniform parameters."""

    name: str
    params: dict[str, float] = field(default_factory=dict)
    enabled: bool = True


class PostProcessStack:
    """Ordered stack of screen-space post-processing shaders (ping-ponged in RaylibBackend)."""

    def __init__(self) -> None:
        self._effects: list[PostEffectEntry] = []

    def add(self, name: str, **params: Any) -> PostEffectEntry:
        key = str(name).strip().lower()
        if key not in POST_EFFECT_SHADERS:
            raise ValueError(
                f"Unknown post-processing effect: {name!r}. Valid: {sorted(POST_EFFECT_SHADERS)}"
            )
        clean_params = {str(k): float(v) for k, v in params.items() if isinstance(v, (int, float))}
        for existing in self._effects:
            if existing.name == key:
                existing.params.update(clean_params)
                existing.enabled = True
                return existing
        entry = PostEffectEntry(name=key, params=clean_params, enabled=True)
        self._effects.append(entry)
        return entry

    def remove(self, name: str) -> bool:
        key = str(name).strip().lower()
        before = len(self._effects)
        self._effects = [e for e in self._effects if e.name != key]
        return len(self._effects) < before

    def clear(self) -> None:
        self._effects.clear()

    def set_effects(self, names: Iterable[str]) -> list[str]:
        self._effects.clear()
        for n in names:
            key = str(n).strip().lower()
            if key in POST_EFFECT_SHADERS:
                self.add(key)
        return self.names()

    def names(self) -> list[str]:
        return [e.name for e in self._effects if e.enabled]

    def entries(self) -> list[PostEffectEntry]:
        return [e for e in self._effects if e.enabled]

    def __len__(self) -> int:
        return len(self.entries())


# ---- Object-Pooled ParticleEmitter (2D & 3D) ----


@dataclass(slots=True)
class Particle:
    """Pooled particle state for 2D or 3D emission."""

    active: bool = False
    x: float = 0.0
    y: float = 0.0
    z: float = 0.0
    vx: float = 0.0
    vy: float = 0.0
    vz: float = 0.0
    age: float = 0.0
    lifetime: float = 1.0
    size: float = 4.0
    size_start: float = 4.0
    size_end: float = 1.0
    color_start: tuple[int, int, int] = (255, 220, 120)
    color_end: tuple[int, int, int] = (255, 80, 40)
    color: tuple[int, int, int] = (255, 220, 120)
    alpha_start: int = 255
    alpha_end: int = 0
    alpha: int = 255


class ParticleEmitter:
    """Object-pooled particle emitter supporting both 2D screen/world and 3D world space."""

    def __init__(
        self,
        x: float = 0.0,
        y: float = 0.0,
        z: float = 0.0,
        *,
        mode: str = "2d",  # "2d" or "3d"
        max_particles: int = 128,
        speed: tuple[float, float] = (1.0, 3.0),
        spread: float = 360.0,
        angle: float = 90.0,
        gravity: tuple[float, float, float] | float = 0.0,
        drag: float = 0.98,
        lifetime: tuple[float, float] = (0.35, 0.8),
        size_start: float = 4.0,
        size_end: float = 1.0,
        color_start: tuple[int, int, int] = (255, 230, 120),
        color_end: tuple[int, int, int] = (255, 80, 30),
        alpha_start: int = 255,
        alpha_end: int = 0,
        z_order: int = -50,
        auto_register: bool = True,
    ) -> None:
        self.x = float(x)
        self.y = float(y)
        self.z = float(z)
        self.mode = "3d" if str(mode).lower() == "3d" else "2d"
        self.max_particles = max(1, int(max_particles))
        self.speed = (float(speed[0]), float(speed[1]))
        self.spread = float(spread)
        self.angle = float(angle)
        if isinstance(gravity, (tuple, list)):
            self.gravity = (float(gravity[0]), float(gravity[1]), float(gravity[2]))
        else:
            # In 2D +Y is down; in 3D +Y is up
            self.gravity = (0.0, float(gravity), 0.0)
        self.drag = max(0.0, min(1.0, float(drag)))
        self.lifetime = (max(0.02, float(lifetime[0])), max(0.02, float(lifetime[1])))
        self.size_start = float(size_start)
        self.size_end = float(size_end)
        self.color_start = (int(color_start[0]), int(color_start[1]), int(color_start[2]))
        self.color_end = (int(color_end[0]), int(color_end[1]), int(color_end[2]))
        self.alpha_start = max(0, min(255, int(alpha_start)))
        self.alpha_end = max(0, min(255, int(alpha_end)))
        self.z_order = int(z_order)

        # Pre-allocated pool (zero per-particle allocation during gameplay)
        self._pool: list[Particle] = [Particle() for _ in range(self.max_particles)]
        self._cursor: int = 0

        if auto_register:
            from .runtime import get_runtime

            rt = get_runtime()
            if rt is not None:
                rt.vfx.register_emitter(self)

    @property
    def active_count(self) -> int:
        return sum(1 for p in self._pool if p.active)

    def iter_active(self) -> list[Particle]:
        return [p for p in self._pool if p.active]

    def _acquire(self) -> Particle:
        # Prefer an inactive slot; otherwise recycle oldest ring-buffer slot
        n = self.max_particles
        for i in range(n):
            idx = (self._cursor + i) % n
            if not self._pool[idx].active:
                self._cursor = (idx + 1) % n
                return self._pool[idx]
        p = self._pool[self._cursor]
        self._cursor = (self._cursor + 1) % n
        return p

    def emit(
        self,
        count: int = 8,
        *,
        x: float | None = None,
        y: float | None = None,
        z: float | None = None,
    ) -> int:
        """Spawn `count` particles from the pre-allocated object pool."""
        ox = self.x if x is None else float(x)
        oy = self.y if y is None else float(y)
        oz = self.z if z is None else float(z)
        emitted = 0
        half_spread = self.spread * 0.5

        for _ in range(max(0, int(count))):
            p = self._acquire()
            spd = random.uniform(self.speed[0], self.speed[1])
            life = random.uniform(self.lifetime[0], self.lifetime[1])
            p.active = True
            p.x, p.y, p.z = ox, oy, oz
            p.age = 0.0
            p.lifetime = life
            p.size_start = self.size_start
            p.size_end = self.size_end
            p.size = self.size_start
            p.color_start = self.color_start
            p.color_end = self.color_end
            p.color = self.color_start
            p.alpha_start = self.alpha_start
            p.alpha_end = self.alpha_end
            p.alpha = self.alpha_start

            if self.mode == "3d":
                az = random.uniform(0.0, math.tau)
                elev = math.radians(random.uniform(-half_spread * 0.5, half_spread * 0.5) + 35.0)
                cos_e = math.cos(elev)
                p.vx = math.cos(az) * cos_e * spd
                p.vy = math.sin(elev) * spd
                p.vz = math.sin(az) * cos_e * spd
            else:
                ang = math.radians(self.angle + random.uniform(-half_spread, half_spread))
                p.vx = math.cos(ang) * spd
                p.vy = -math.sin(ang) * spd
                p.vz = 0.0
            emitted += 1
        return emitted

    def update(self, dt: float) -> None:
        gx, gy, gz = self.gravity
        drag = self.drag
        for p in self._pool:
            if not p.active:
                continue
            p.age += dt
            if p.age >= p.lifetime:
                p.active = False
                continue
            p.vx = (p.vx + gx * dt) * drag
            p.vy = (p.vy + gy * dt) * drag
            p.vz = (p.vz + gz * dt) * drag
            p.x += p.vx * dt * 60.0
            p.y += p.vy * dt * 60.0
            p.z += p.vz * dt * 60.0

            t = max(0.0, min(1.0, p.age / max(1e-5, p.lifetime)))
            p.size = p.size_start + (p.size_end - p.size_start) * t
            p.alpha = max(0, min(255, round(p.alpha_start + (p.alpha_end - p.alpha_start) * t)))
            p.color = (
                max(0, min(255, round(p.color_start[0] + (p.color_end[0] - p.color_start[0]) * t))),
                max(0, min(255, round(p.color_start[1] + (p.color_end[1] - p.color_start[1]) * t))),
                max(0, min(255, round(p.color_start[2] + (p.color_end[2] - p.color_start[2]) * t))),
            )

    def clear(self) -> None:
        for p in self._pool:
            p.active = False


class TrailPoint:
    """Single sample in a 2D/3D ribbon trail."""

    __slots__ = ("x", "y", "z", "age", "lifetime")

    def __init__(self, x: float, y: float, z: float, lifetime: float) -> None:
        self.x = float(x)
        self.y = float(y)
        self.z = float(z)
        self.age = 0.0
        self.lifetime = max(0.01, float(lifetime))


class TrailRenderer:
    """Tapered 2D/3D motion trail for sword arcs, dashes, and projectiles."""

    def __init__(
        self,
        *,
        mode: str = "2d",
        max_points: int = 32,
        lifetime: float = 0.25,
        width_start: float = 10.0,
        width_end: float = 1.0,
        color_start: tuple[int, int, int] = (180, 220, 255),
        color_end: tuple[int, int, int] = (80, 120, 255),
        alpha_start: int = 220,
        alpha_end: int = 0,
        min_distance: float = 2.0,
        emitting: bool = True,
        z_order: int = 0,
        auto_register: bool = True,
    ) -> None:
        self.mode = "3d" if str(mode).lower() == "3d" else "2d"
        self.max_points = max(2, int(max_points))
        self.lifetime = max(0.02, float(lifetime))
        self.width_start = max(0.5, float(width_start))
        self.width_end = max(0.1, float(width_end))
        self.color_start = (int(color_start[0]), int(color_start[1]), int(color_start[2]))
        self.color_end = (int(color_end[0]), int(color_end[1]), int(color_end[2]))
        self.alpha_start = max(0, min(255, int(alpha_start)))
        self.alpha_end = max(0, min(255, int(alpha_end)))
        self.min_distance = max(0.0, float(min_distance))
        self.emitting = bool(emitting)
        self.z_order = int(z_order)
        self._points: list[TrailPoint] = []
        self._target: Any = None
        self._offset: tuple[float, float, float] = (0.0, 0.0, 0.0)

        if auto_register:
            from .runtime import get_runtime

            rt = get_runtime()
            if rt is not None:
                rt.vfx.register_trail(self)

    def attach(self, target: Any, offset: tuple[float, float, float] = (0.0, 0.0, 0.0)) -> TrailRenderer:
        """Automatically track a `Process` or `Process3D` each frame while `emitting` is True."""
        self._target = target
        self._offset = (float(offset[0]), float(offset[1]), float(offset[2]))
        return self

    def detach(self) -> None:
        self._target = None

    def add_point(self, x: float, y: float, z: float = 0.0, *, force: bool = False) -> bool:
        fx, fy, fz = float(x), float(y), float(z)
        if not force and self._points and self.min_distance > 0.0:
            last = self._points[-1]
            dx = fx - last.x
            dy = fy - last.y
            dz = fz - last.z if self.mode == "3d" else 0.0
            if (dx * dx + dy * dy + dz * dz) < (self.min_distance * self.min_distance):
                return False
        self._points.append(TrailPoint(fx, fy, fz, self.lifetime))
        if len(self._points) > self.max_points:
            del self._points[0 : len(self._points) - self.max_points]
        return True

    @property
    def active_count(self) -> int:
        return len(self._points)

    def iter_points(self) -> list[TrailPoint]:
        return list(self._points)

    def sample_style(self, age_ratio: float) -> tuple[float, tuple[int, int, int], int]:
        """Return `(width, rgb, alpha)` interpolated for `age_ratio` in `[0.0, 1.0]`."""
        t = max(0.0, min(1.0, float(age_ratio)))
        w = self.width_start + (self.width_end - self.width_start) * t
        a = max(0, min(255, round(self.alpha_start + (self.alpha_end - self.alpha_start) * t)))
        c = (
            max(0, min(255, round(self.color_start[0] + (self.color_end[0] - self.color_start[0]) * t))),
            max(0, min(255, round(self.color_start[1] + (self.color_end[1] - self.color_start[1]) * t))),
            max(0, min(255, round(self.color_start[2] + (self.color_end[2] - self.color_start[2]) * t))),
        )
        return w, c, a

    def update(self, dt: float) -> None:
        step_dt = max(0.0, float(dt))
        kept: list[TrailPoint] = []
        for pt in self._points:
            pt.age += step_dt
            if pt.age < pt.lifetime:
                kept.append(pt)
        self._points = kept

        if self.emitting and self._target is not None:
            state = getattr(self._target, "state", None)
            if state is not None and getattr(state, "name", None) == "DEAD":
                self._target = None
                return
            ox, oy, oz = self._offset
            tx = float(getattr(self._target, "x", 0.0)) + ox
            ty = float(getattr(self._target, "y", 0.0)) + oy
            tz = float(getattr(self._target, "z", 0.0)) + oz if self.mode == "3d" else 0.0
            self.add_point(tx, ty, tz)

    def clear(self) -> None:
        self._points.clear()


@dataclass(slots=True)
class Afterimage:
    """Fading ghost snapshot of a 2D `Process` or 2.5D `Process3D` sprite (ideal for dashes)."""

    x: float
    y: float
    z: float
    fpg: Any
    graph: int | str
    mode: str = "2d"
    angle: float = 0.0
    size: float = 100.0
    flags: int = 0
    scale: tuple[float, float, float] = (1.0, 1.0, 1.0)
    sprite_mode: str = "billboard"
    pixels_per_unit: float = 16.0
    color: tuple[int, int, int] = (140, 200, 255)
    alpha_start: int = 160
    alpha_end: int = 0
    lifetime: float = 0.22
    age: float = 0.0
    z_order: int = 0
    scroll_id: int | None = None
    region: int = 0

    @property
    def active(self) -> bool:
        return self.age < self.lifetime

    @property
    def current_alpha(self) -> int:
        t = max(0.0, min(1.0, self.age / max(1e-5, self.lifetime)))
        return max(0, min(255, round(self.alpha_start + (self.alpha_end - self.alpha_start) * t)))


@dataclass(slots=True)
class TelegraphDecal:
    """Ground-projected attack warning indicator (`circle`, `cone`, `line`, `rect`) with 0..1 fill progress."""

    shape: str = "circle"
    x: float = 0.0
    y: float = 0.0
    z: float = 0.0
    mode: str = "2d"
    radius: float = 48.0
    length: float = 120.0
    width: float = 24.0
    angle: float = 0.0  # degrees
    arc_deg: float = 60.0  # cone opening angle in degrees
    duration: float = 0.8  # seconds (0 = manual progress control)
    age: float = 0.0
    progress: float = 0.0
    color: tuple[int, int, int] = (255, 65, 65)
    fill_alpha: int = 75
    border_alpha: int = 215
    z_order: int = 10
    active: bool = True

    def __post_init__(self) -> None:
        self.shape = str(self.shape).strip().lower()
        if self.shape not in ("circle", "cone", "line", "rect"):
            raise ValueError(f"Unsupported TelegraphDecal shape: {self.shape!r}")
        self.mode = "3d" if str(self.mode).strip().lower() == "3d" else "2d"
        self.progress = max(0.0, min(1.0, float(self.progress)))

    def update(self, dt: float) -> None:
        if not self.active:
            return
        if self.duration > 0.0:
            self.age += max(0.0, float(dt))
            self.progress = max(0.0, min(1.0, self.age / self.duration))
            if self.age >= self.duration:
                self.active = False


class VFXManager:
    """Central coordinator for post-processing, hit-stop, camera shake, particles, trails, afterimages, and telegraphs."""

    def __init__(self) -> None:
        self.post_process = PostProcessStack()
        self.emitters: list[ParticleEmitter] = []
        self.trails: list[TrailRenderer] = []
        self.afterimages: list[Afterimage] = []
        self.telegraphs: list[TelegraphDecal] = []
        self.hit_stop_frames: int = 0
        self.global_shake = CameraShakeState()

    def register_emitter(self, emitter: ParticleEmitter) -> ParticleEmitter:
        if emitter not in self.emitters:
            self.emitters.append(emitter)
        return emitter

    def unregister_emitter(self, emitter: ParticleEmitter) -> None:
        if emitter in self.emitters:
            self.emitters.remove(emitter)

    def register_trail(self, trail: TrailRenderer) -> TrailRenderer:
        if trail not in self.trails:
            self.trails.append(trail)
        return trail

    def unregister_trail(self, trail: TrailRenderer) -> None:
        if trail in self.trails:
            self.trails.remove(trail)

    def register_telegraph(self, decal: TelegraphDecal) -> TelegraphDecal:
        if decal not in self.telegraphs:
            self.telegraphs.append(decal)
        return decal

    def unregister_telegraph(self, decal: TelegraphDecal) -> None:
        if decal in self.telegraphs:
            self.telegraphs.remove(decal)

    def spawn_afterimage(
        self,
        proc: Any,
        *,
        lifetime: float = 0.22,
        color: tuple[int, int, int] = (140, 200, 255),
        alpha: int = 160,
    ) -> Afterimage | None:
        """Capture a fading sprite ghost from a `Process` or `Process3D`."""
        graph = getattr(proc, "graph", None)
        if graph is None or graph == 0:
            return None
        fpg_obj = proc.resolve_fpg() if hasattr(proc, "resolve_fpg") else getattr(proc, "fpg", None)
        if fpg_obj is None:
            return None
        is_3d = bool(getattr(proc, "is_3d", False))
        scale_val = getattr(proc, "scale", (1.0, 1.0, 1.0))
        if isinstance(scale_val, (int, float)):
            s3 = (float(scale_val), float(scale_val), float(scale_val))
        else:
            s3 = (float(scale_val[0]), float(scale_val[1]), float(scale_val[2]))
        ghost = Afterimage(
            x=float(getattr(proc, "x", 0.0)),
            y=float(getattr(proc, "y", 0.0)),
            z=float(getattr(proc, "z", 0.0)),
            fpg=fpg_obj,
            graph=graph,
            mode="3d" if is_3d else "2d",
            angle=float(getattr(proc, "angle", 0.0)),
            size=float(getattr(proc, "size", 100.0)),
            flags=int(getattr(proc, "flags", 0)),
            scale=s3,
            sprite_mode=str(getattr(proc, "sprite_mode", None) or "billboard"),
            pixels_per_unit=float(getattr(proc, "pixels_per_unit", 16.0)),
            color=(int(color[0]), int(color[1]), int(color[2])),
            alpha_start=max(0, min(255, int(alpha))),
            alpha_end=0,
            lifetime=max(0.02, float(lifetime)),
            z_order=int(getattr(proc, "z", 0)) + 1 if not is_3d else 0,
            scroll_id=getattr(proc, "scroll_id", None),
            region=int(getattr(proc, "region", 0)),
        )
        self.afterimages.append(ghost)
        return ghost

    def hit_stop(self, frames: int) -> None:
        self.hit_stop_frames = max(self.hit_stop_frames, max(0, int(frames)))

    def consume_hit_stop(self) -> bool:
        """Return True if this frame is frozen by hit-stop (and decrement counter)."""
        if self.hit_stop_frames > 0:
            self.hit_stop_frames -= 1
            return True
        return False

    def trigger_shake(self, intensity: float, duration_frames: int, decay: float = 0.9) -> None:
        self.global_shake.trigger(intensity, duration_frames, decay=decay)

    def update(self, dt: float) -> None:
        step_dt = max(0.0, float(dt))
        self.global_shake.update()
        for em in self.emitters:
            em.update(step_dt)
        for tr in self.trails:
            tr.update(step_dt)
        if self.afterimages:
            alive_ghosts: list[Afterimage] = []
            for gh in self.afterimages:
                gh.age += step_dt
                if gh.active:
                    alive_ghosts.append(gh)
            self.afterimages = alive_ghosts
        if self.telegraphs:
            alive_decals: list[TelegraphDecal] = []
            for dec in self.telegraphs:
                dec.update(step_dt)
                if dec.active:
                    alive_decals.append(dec)
            self.telegraphs = alive_decals

    def clear(self) -> None:
        self.post_process.clear()
        self.emitters.clear()
        self.trails.clear()
        self.afterimages.clear()
        self.telegraphs.clear()
        self.hit_stop_frames = 0
        self.global_shake = CameraShakeState()
