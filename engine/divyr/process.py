"""Core Process abstraction, flags, lifecycle states, signals, and frame yields."""

from __future__ import annotations

import math
from dataclasses import dataclass
from enum import Enum
from typing import TYPE_CHECKING, Any, Generator

if TYPE_CHECKING:
    from .fpg import Fpg
    from .scheduler import Scheduler

# Classic DIV rendering bitflags
FLAG_NONE: int = 0
FLAG_FLIP_H: int = 1
FLAG_FLIP_V: int = 2
FLAG_FLIP_HV: int = FLAG_FLIP_H | FLAG_FLIP_V


class ProcessState(str, Enum):
    """Lifecycle state of a Divyr Process."""

    ALIVE = "ALIVE"
    SLEEPING = "SLEEPING"
    FROZEN = "FROZEN"
    DEAD = "DEAD"


class Signal(str, Enum):
    """Classic DIV process control signals."""

    S_KILL = "S_KILL"
    S_SLEEP = "S_SLEEP"
    S_FREEZE = "S_FREEZE"
    S_WAKEUP = "S_WAKEUP"
    S_KILL_TREE = "S_KILL_TREE"
    S_SLEEP_TREE = "S_SLEEP_TREE"
    S_FREEZE_TREE = "S_FREEZE_TREE"
    S_WAKEUP_TREE = "S_WAKEUP_TREE"


# Export classic DIV signal constants at module level
S_KILL = Signal.S_KILL
S_SLEEP = Signal.S_SLEEP
S_FREEZE = Signal.S_FREEZE
S_WAKEUP = Signal.S_WAKEUP
S_KILL_TREE = Signal.S_KILL_TREE
S_SLEEP_TREE = Signal.S_SLEEP_TREE
S_FREEZE_TREE = Signal.S_FREEZE_TREE
S_WAKEUP_TREE = Signal.S_WAKEUP_TREE


@dataclass(frozen=True, slots=True)
class FrameYield:
    """Sentinel yielded by Process.main() via `yield frame(percentage)`."""

    percentage: float = 100.0


def frame(percentage: float = 100.0) -> FrameYield:
    """Yield control back to the Divyr scheduler for `percentage`% of a frame.

    Examples:
        - `yield frame()` or `yield frame(100)`: run once per frame.
        - `yield frame(200)`: skip 1 frame (execute every 2nd frame).
        - `yield frame(50)`: execute 2 steps within the same frame.
    """
    return FrameYield(float(percentage))


class Process:
    """Base class for all DIV-style autonomous game processes.

    Subclasses implement `main(self)` as a generator using `yield frame()`.
    When instantiated while a Scheduler/Runtime is active, the process is
    automatically registered and linked into the process hierarchy (`father`,
    `son`, `bigbro`, `smallbro`).
    """

    id: int
    x: float
    y: float
    z: int
    graph: int | str | None
    fpg: Fpg | int | None
    size: float
    angle: float
    alpha: int
    flags: int
    priority: int
    region: int
    scroll_id: int | None
    visible: bool

    state: ProcessState
    father: Process | None
    son: Process | None
    bigbro: Process | None
    smallbro: Process | None

    _scheduler: Scheduler | None
    _generator: Generator[Any, None, None] | None
    _frame_debt: float
    _last_frame_percent: float
    _started: bool
    _flash_frames: int
    _flash_color: tuple[int, int, int]
    _palette_map: dict[tuple[int, int, int], tuple[int, int, int]] | None

    def __new__(cls, *args: Any, **kwargs: Any) -> Process:
        instance = super().__new__(cls)
        # Initialize classic DIV attributes before __init__ runs so even
        # subclasses that omit super().__init__() have valid defaults.
        instance.id = 0
        instance.x = 0.0
        instance.y = 0.0
        instance.z = 0
        instance.graph = None
        instance.fpg = None
        instance.size = 100.0
        instance.angle = 0.0
        instance.alpha = 255
        instance.flags = FLAG_NONE
        instance.priority = 0
        instance.region = 0
        instance.scroll_id = None
        instance.visible = True

        instance.state = ProcessState.ALIVE
        instance.father = None
        instance.son = None
        instance.bigbro = None
        instance.smallbro = None

        instance._scheduler = None
        instance._generator = None
        instance._frame_debt = 0.0
        instance._last_frame_percent = 100.0
        instance._started = False
        instance._flash_frames = 0
        instance._flash_color = (255, 255, 255)
        instance._palette_map = None

        # Auto-register if there is an active scheduler
        from .scheduler import get_active_scheduler

        sched = get_active_scheduler()
        if sched is not None:
            sched.spawn(instance)
        return instance

    def __init__(
        self,
        *,
        x: float | None = None,
        y: float | None = None,
        z: int | None = None,
        graph: int | str | None = None,
        fpg: Fpg | int | None = None,
        size: float | None = None,
        angle: float | None = None,
        alpha: int | None = None,
        flags: int | None = None,
        priority: int | None = None,
        region: int | None = None,
        scroll_id: int | None = None,
    ) -> None:
        if x is not None:
            self.x = float(x)
        if y is not None:
            self.y = float(y)
        if z is not None:
            self.z = int(z)
        if graph is not None:
            self.graph = graph
        if fpg is not None:
            self.fpg = fpg
        if size is not None:
            self.size = float(size)
        if angle is not None:
            self.angle = float(angle)
        if alpha is not None:
            self.alpha = max(0, min(255, int(alpha)))
        if flags is not None:
            self.flags = int(flags)
        if priority is not None:
            self.priority = int(priority)
        if region is not None:
            self.region = int(region)
        if scroll_id is not None:
            self.scroll_id = scroll_id

    def main(self) -> Generator[Any, None, None]:
        """Override in subclasses with process logic yielding `frame()`."""
        if False:  # pragma: no cover - makes default method a generator
            yield frame()

    def on_kill(self) -> None:
        """Optional lifecycle hook called once when the process transitions to DEAD."""

    @property
    def children(self) -> list[Process]:
        """Return all currently linked child processes (oldest to newest)."""
        result: list[Process] = []
        # `son` points to the most recently spawned child; `bigbro` walks to older siblings.
        cur = self.son
        while cur is not None:
            result.append(cur)
            cur = cur.bigbro
        result.reverse()
        return result

    @property
    def alive(self) -> bool:
        """True if the process has not been killed."""
        return self.state != ProcessState.DEAD

    def advance(self, distance: float, angle: float | None = None) -> None:
        """Move `(x, y)` forward by `distance` along `angle` (degrees, CCW from +X)."""
        ang = self.angle if angle is None else angle
        rad = math.radians(ang)
        self.x += math.cos(rad) * distance
        self.y -= math.sin(rad) * distance

    def resolve_fpg(self) -> Fpg | None:
        """Resolve this process's FPG reference to an `Fpg` object, if available."""
        from .fpg import Fpg, resolve_fpg

        if isinstance(self.fpg, Fpg):
            return self.fpg
        return resolve_fpg(self.fpg)

    def get_point(self, point_id: int) -> tuple[float, float]:
        """Return world/screen `(x, y)` of control point `point_id` transformed by
        `x`, `y`, `angle`, `size`, and `flags`.

        Control point 0 is the sprite pivot (defaults to sprite center `(w/2, h/2)`).
        If the process has no valid FPG/graph or the point is not defined, returns `(self.x, self.y)`.
        """
        fpg_obj = self.resolve_fpg()
        if fpg_obj is None or self.graph is None or self.graph == 0:
            return (self.x, self.y)

        sprite = fpg_obj.get(self.graph)
        if sprite is None:
            return (self.x, self.y)

        pivot_x, pivot_y = sprite.get_control_point(0)
        px, py = sprite.get_control_point(point_id)

        dx = px - pivot_x
        dy = py - pivot_y

        if self.flags & FLAG_FLIP_H:
            dx = -dx
        if self.flags & FLAG_FLIP_V:
            dy = -dy

        scale = self.size / 100.0
        dx *= scale
        dy *= scale

        # Classic DIV rotation rotates counter-clockwise visually on screen (+x right, +y down)
        if self.angle != 0.0:
            rad = math.radians(self.angle)
            cos_a = math.cos(rad)
            sin_a = math.sin(rad)
            rx = dx * cos_a + dy * sin_a
            ry = -dx * sin_a + dy * cos_a
        else:
            rx, ry = dx, dy

        return (self.x + rx, self.y + ry)

    def collision(self, target: type[Process] | Process | None = None) -> Process | None:
        """Check pixel-perfect collision between `self` and `target`."""
        from .collision import collision as _collision

        return _collision(self, target)

    def send_signal(self, sig: Signal | str) -> int:
        """Send a signal to this process."""
        return signal(self, sig)

    def flash(self, frames: int = 6, color: tuple[int, int, int] = (255, 255, 255)) -> None:
        """Trigger a hit-flash tint effect for `frames` logical frames."""
        self._flash_frames = max(0, int(frames))
        self._flash_color = (
            max(0, min(255, int(color[0]))),
            max(0, min(255, int(color[1]))),
            max(0, min(255, int(color[2]))),
        )

    def palette_swap(
        self,
        mapping: dict[tuple[int, int, int], tuple[int, int, int]] | None,
    ) -> None:
        """Set or clear a retro RGB->RGB color replacement mapping for this process."""
        if not mapping:
            self._palette_map = None
            return
        self._palette_map = {
            (int(k[0]), int(k[1]), int(k[2])): (int(v[0]), int(v[1]), int(v[2]))
            for k, v in mapping.items()
        }

    def tween(
        self,
        attr: str,
        end_value: float | tuple[float, ...],
        duration_frames: int,
        *,
        ease: str = "ease_out_quad",
    ) -> Generator[FrameYield, None, None]:
        """Yield-from helper interpolating `self.<attr>` over `duration_frames`."""
        from .vfx import tween as _tween

        return _tween(self, attr, end_value, duration_frames, ease=ease)

    def spawn_afterimage(
        self,
        *,
        lifetime: float = 0.22,
        color: tuple[int, int, int] = (140, 200, 255),
        alpha: int = 160,
    ) -> Any:
        """Spawn a fading ghost snapshot of this process (ideal for dashes)."""
        from .runtime import get_runtime

        rt = get_runtime()
        if rt is None:
            return None
        return rt.vfx.spawn_afterimage(self, lifetime=lifetime, color=color, alpha=alpha)

    def play_anim(
        self,
        clip_or_name: Any,
        *,
        restart: bool = False,
        speed: float = 1.0,
        on_event: Any = None,
    ) -> list[str]:
        """Play a named `AnimationClip` from this process's FPG and sync `self.graph`."""
        from .fpg import AnimationController

        ctrl = getattr(self, "_anim_ctrl", None)
        fpg_obj = self.resolve_fpg()
        if ctrl is None:
            ctrl = AnimationController(fpg=fpg_obj, on_event=on_event)
            self._anim_ctrl = ctrl
        else:
            ctrl.fpg = fpg_obj
            if on_event is not None:
                ctrl.on_event = on_event
        events = ctrl.play(clip_or_name, restart=restart, speed=speed)
        if ctrl.current_graph is not None:
            self.graph = ctrl.current_graph
        return events

    def step_anim(self, dt: float | None = None) -> list[str]:
        """Advance the active `AnimationController`, update `self.graph`, and return fired frame events."""
        ctrl = getattr(self, "_anim_ctrl", None)
        if ctrl is None:
            return []
        if dt is None:
            from .runtime import get_runtime

            rt = get_runtime()
            step_dt = (1.0 / max(1, rt.target_fps)) if rt is not None else (1.0 / 60.0)
        else:
            step_dt = float(dt)
        events = ctrl.update(step_dt)
        if ctrl.current_graph is not None:
            self.graph = ctrl.current_graph
        return events

    def enable_physics(
        self,
        *,
        body_type: str = "dynamic",
        shape: str = "box",
        mass: float = 1.0,
        friction: float = 0.7,
        elasticity: float = 0.1,
        size: tuple[float, float] | None = None,
        radius: float | None = None,
    ) -> Any:
        """Attach a 2D `pymunk` rigid body synced with `self.x`, `self.y`, and `self.angle`."""
        from .runtime import get_runtime

        rt = get_runtime()
        if rt is None:
            raise RuntimeError("Process.enable_physics() requires an active Divyr Runtime")
        return rt.physics_2d.register_body(
            self,
            body_type=body_type,
            shape=shape,
            mass=mass,
            friction=friction,
            elasticity=elasticity,
            size=size,
            radius=radius,
        )

    def apply_impulse(self, ix: float, iy: float) -> bool:
        """Apply a 2D physics impulse to this process's `pymunk` body."""
        from .runtime import get_runtime

        rt = get_runtime()
        return rt.physics_2d.apply_impulse(self.id, ix, iy) if rt is not None else False

    def set_velocity(self, vx: float, vy: float) -> bool:
        """Set the 2D physics linear velocity of this process's `pymunk` body."""
        from .runtime import get_runtime

        rt = get_runtime()
        return rt.physics_2d.set_velocity(self.id, vx, vy) if rt is not None else False

    def _resolve_graph_id_int(self) -> int:
        if self.graph is None:
            return 0
        if isinstance(self.graph, int):
            return max(0, self.graph)
        fpg_obj = self.resolve_fpg()
        if fpg_obj is not None:
            sprite = fpg_obj.get(self.graph)
            if sprite is not None:
                return sprite.id
        return 0

    def _resolve_fpg_id_int(self) -> int:
        if self.fpg is None:
            fpg_obj = self.resolve_fpg()
            return fpg_obj.id if fpg_obj is not None else 0
        if isinstance(self.fpg, int):
            return max(0, self.fpg)
        return int(getattr(self.fpg, "id", 0))

    def to_summary_dict(self) -> dict[str, Any]:
        """Serialize ProcessSummary matching protocol/schema.json."""
        return {
            "id": int(self.id),
            "type": type(self).__name__,
            "state": self.state.value,
            "father_id": self.father.id if self.father is not None else None,
            "son_id": self.son.id if self.son is not None else None,
            "bigbro_id": self.bigbro.id if self.bigbro is not None else None,
            "smallbro_id": self.smallbro.id if self.smallbro is not None else None,
            "x": round(float(self.x), 3),
            "y": round(float(self.y), 3),
            "z": int(self.z),
            "graph": self._resolve_graph_id_int(),
            "fpg": self._resolve_fpg_id_int(),
            "size": round(float(self.size), 3),
            "angle": round(float(self.angle), 3),
            "alpha": max(0, min(255, int(self.alpha))),
            "flags": int(self.flags) & 3,
            "priority": int(self.priority),
            "space": "2d",
            "visible": bool(self.visible),
        }

    def to_detail_dict(self) -> dict[str, Any]:
        """Serialize ProcessDetail matching protocol/schema.json."""
        _builtin_keys = {
            "id", "x", "y", "z", "graph", "fpg", "size", "angle", "alpha",
            "flags", "priority", "region", "scroll_id", "visible", "state",
            "father", "son", "bigbro", "smallbro",
        }
        user_locals: dict[str, Any] = {}
        for k, v in self.__dict__.items():
            if k.startswith("_") or k in _builtin_keys:
                continue
            if isinstance(v, (bool, int, float, str)) or v is None:
                user_locals[k] = v
            elif isinstance(v, (list, tuple)) and all(
                isinstance(item, (bool, int, float, str, type(None))) for item in v
            ):
                user_locals[k] = list(v)
            else:
                user_locals[k] = repr(v)

        detail = self.to_summary_dict()
        detail["frame_percent"] = round(float(self._last_frame_percent), 3)
        detail["children_ids"] = [c.id for c in self.children]
        detail["locals"] = user_locals
        return detail

    def __repr__(self) -> str:
        return (
            f"<{type(self).__name__} id={self.id} state={self.state.value} "
            f"pos=({self.x:.1f}, {self.y:.1f}) z={self.z} graph={self.graph}>"
        )


def signal(target: Process | int | type[Process] | None, sig: Signal | str) -> int:
    """Send a DIV signal to a process, process ID, or all instances of a Process class.

    Returns the number of processes affected.
    """
    from .scheduler import get_active_scheduler

    if target is None:
        return 0

    sched: Scheduler | None = None
    if isinstance(target, Process):
        sched = target._scheduler or get_active_scheduler()
    else:
        sched = get_active_scheduler()

    if sched is None:
        return 0
    return sched.signal(target, sig)
