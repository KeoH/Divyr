"""Optional decoupled 2D (`pymunk`) and 3D (`rapier3d`) rigid-body physics worlds.

Both libraries are lazily imported only when a process calls `enable_physics(...)`
or `enable_physics_3d(...)`. If not installed, a clear `ImportError` directs the
user to install `divyr[physics]`.
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any

if TYPE_CHECKING:
    from .process import Process
    from .process3d import Process3D
    from .scheduler import Scheduler


def _require_pymunk() -> Any:
    try:
        import pymunk  # type: ignore[import-not-found]
    except ImportError as exc:
        raise ImportError(
            "2D rigid-body physics requires `pymunk`. Install optional physics extras with: "
            '`pip install "divyr[physics]"` or `uv sync --extra physics`.'
        ) from exc
    return pymunk


def _require_rapier3d() -> Any:
    try:
        import rapier3d  # type: ignore[import-not-found]
    except ImportError as exc:
        raise ImportError(
            "3D rigid-body physics requires `rapier3d`. Install optional physics extras with: "
            '`pip install "divyr[physics]"` or `uv sync --extra physics`.'
        ) from exc
    return rapier3d


@dataclass(slots=True)
class _Body2DEntry:
    proc: Process
    body: Any
    shape: Any
    body_type: str


class PhysicsWorld2D:
    """Lazy `pymunk.Space` manager synchronized with DIV 2D `Process` instances."""

    def __init__(self, gravity: tuple[float, float] = (0.0, 900.0)) -> None:
        self._gravity = (float(gravity[0]), float(gravity[1]))
        self._space: Any = None
        self._entries: dict[int, _Body2DEntry] = {}

    def _ensure_space(self) -> Any:
        if self._space is None:
            pymunk = _require_pymunk()
            space = pymunk.Space()
            space.gravity = self._gravity
            self._space = space
        return self._space

    @property
    def gravity(self) -> tuple[float, float]:
        return self._gravity

    @gravity.setter
    def gravity(self, value: tuple[float, float]) -> None:
        self._gravity = (float(value[0]), float(value[1]))
        if self._space is not None:
            self._space.gravity = self._gravity

    @property
    def body_count(self) -> int:
        return len(self._entries)

    def register_body(
        self,
        proc: Process,
        *,
        body_type: str = "dynamic",
        shape: str = "box",
        mass: float = 1.0,
        friction: float = 0.7,
        elasticity: float = 0.1,
        size: tuple[float, float] | None = None,
        radius: float | None = None,
    ) -> Any:
        pymunk = _require_pymunk()
        space = self._ensure_space()

        # Remove existing body if re-enabling
        if proc.id in self._entries:
            self.remove_body(proc.id)

        btype = str(body_type).strip().lower()
        shape_kind = str(shape).strip().lower()

        # Infer default dimensions from sprite if available
        default_w, default_h = 16.0, 16.0
        fpg_obj = proc.resolve_fpg()
        if fpg_obj is not None and proc.graph is not None:
            sp = fpg_obj.get(proc.graph)
            if sp is not None:
                sc = max(0.01, proc.size / 100.0)
                default_w = max(2.0, sp.width * sc)
                default_h = max(2.0, sp.height * sc)

        bw, bh = (float(size[0]), float(size[1])) if size is not None else (default_w, default_h)
        rad = float(radius) if radius is not None else max(bw, bh) * 0.5
        m = max(0.001, float(mass))

        if btype == "static":
            body = pymunk.Body(body_type=pymunk.Body.STATIC)
        elif btype == "kinematic":
            body = pymunk.Body(body_type=pymunk.Body.KINEMATIC)
        else:
            btype = "dynamic"
            if shape_kind == "circle":
                moment = pymunk.moment_for_circle(m, 0.0, rad)
            else:
                moment = pymunk.moment_for_box(m, (bw, bh))
            body = pymunk.Body(m, moment, body_type=pymunk.Body.DYNAMIC)

        body.position = (float(proc.x), float(proc.y))
        # Classic DIV angle is CCW; pymunk screen-space (+Y down) angle is CW
        body.angle = -math.radians(float(proc.angle))

        if shape_kind == "circle":
            pm_shape = pymunk.Circle(body, rad)
        else:
            pm_shape = pymunk.Poly.create_box(body, (bw, bh))
        pm_shape.friction = float(friction)
        pm_shape.elasticity = float(elasticity)

        space.add(body, pm_shape)
        self._entries[proc.id] = _Body2DEntry(proc=proc, body=body, shape=pm_shape, body_type=btype)
        return body

    def remove_body(self, proc_id: int) -> bool:
        entry = self._entries.pop(int(proc_id), None)
        if entry is None:
            return False
        if self._space is not None:
            try:
                self._space.remove(entry.shape, entry.body)
            except Exception:
                pass
        return True

    def apply_impulse(self, proc_id: int, ix: float, iy: float) -> bool:
        entry = self._entries.get(int(proc_id))
        if entry is None:
            return False
        entry.body.apply_impulse_at_local_point((float(ix), float(iy)), (0.0, 0.0))
        return True

    def set_velocity(self, proc_id: int, vx: float, vy: float) -> bool:
        entry = self._entries.get(int(proc_id))
        if entry is None:
            return False
        entry.body.velocity = (float(vx), float(vy))
        return True

    def get_velocity(self, proc_id: int) -> tuple[float, float]:
        entry = self._entries.get(int(proc_id))
        if entry is None:
            return (0.0, 0.0)
        vx, vy = entry.body.velocity
        return (float(vx), float(vy))

    def step(self, dt: float, scheduler: Scheduler | None = None) -> None:
        if self._space is None or not self._entries:
            return

        # 1. Remove bodies for dead processes & push kinematic transforms
        dead_ids: list[int] = []
        for pid, entry in list(self._entries.items()):
            if scheduler is not None and scheduler.get(pid) is None:
                dead_ids.append(pid)
                continue
            if not entry.proc.alive:
                dead_ids.append(pid)
                continue
            if entry.body_type == "kinematic":
                entry.body.position = (float(entry.proc.x), float(entry.proc.y))
                entry.body.angle = -math.radians(float(entry.proc.angle))

        for pid in dead_ids:
            self.remove_body(pid)

        if not self._entries:
            return

        # 2. Step pymunk
        self._space.step(max(1e-4, float(dt)))

        # 3. Sync dynamic bodies back into DIV Process attributes
        for entry in self._entries.values():
            if entry.body_type == "dynamic":
                px, py = entry.body.position
                entry.proc.x = float(px)
                entry.proc.y = float(py)
                entry.proc.angle = -math.degrees(float(entry.body.angle))

    def clear(self) -> None:
        for pid in list(self._entries.keys()):
            self.remove_body(pid)
        self._space = None


@dataclass(slots=True)
class _Body3DEntry:
    proc: Process3D
    handle: Any
    body_type: str


class PhysicsWorld3D:
    """Lazy `rapier3d.PhysicsWorld` manager synchronized with `Process3D` instances."""

    def __init__(self, gravity: tuple[float, float, float] = (0.0, -9.81, 0.0)) -> None:
        self._gravity = (float(gravity[0]), float(gravity[1]), float(gravity[2]))
        self._world: Any = None
        self._entries: dict[int, _Body3DEntry] = {}

    def _ensure_world(self) -> Any:
        if self._world is None:
            r = _require_rapier3d()
            world = r.PhysicsWorld(gravity=r.Vec3(*self._gravity))
            self._world = world
        return self._world

    @property
    def gravity(self) -> tuple[float, float, float]:
        return self._gravity

    @gravity.setter
    def gravity(self, value: tuple[float, float, float]) -> None:
        self._gravity = (float(value[0]), float(value[1]), float(value[2]))
        if self._world is not None:
            r = _require_rapier3d()
            self._world.gravity = r.Vec3(*self._gravity)

    @property
    def body_count(self) -> int:
        return len(self._entries)

    def register_body(
        self,
        proc: Process3D,
        *,
        body_type: str = "dynamic",
        shape: str = "box",
        mass: float = 1.0,
        friction: float = 0.7,
        restitution: float = 0.1,
        size: tuple[float, float, float] | None = None,
        radius: float | None = None,
        height: float | None = None,
    ) -> Any:
        r = _require_rapier3d()
        world = self._ensure_world()

        if proc.id in self._entries:
            self.remove_body(proc.id)

        btype = str(body_type).strip().lower()
        shape_kind = str(shape).strip().lower()
        pos = r.Vec3(float(proc.x), float(proc.y), float(proc.z))
        rot = r.Rotation3.from_euler_angles(
            math.radians(float(proc.rx)),
            math.radians(float(proc.ry)),
            math.radians(float(proc.rz)),
        )
        rot_axis = rot.scaled_axis

        if btype == "static":
            rb_builder = r.RigidBody.fixed(translation=pos, rotation=rot_axis)
        elif btype == "kinematic":
            rb_builder = r.RigidBody.kinematic_position_based(translation=pos, rotation=rot_axis)
        else:
            btype = "dynamic"
            rb_builder = r.RigidBody.dynamic(translation=pos, rotation=rot_axis)

        sx, sy, sz = (
            (float(size[0]), float(size[1]), float(size[2]))
            if size is not None
            else (abs(proc.scale_x), abs(proc.scale_y), abs(proc.scale_z))
        )
        rad = float(radius) if radius is not None else max(0.1, max(sx, sz) * 0.5)
        h = float(height) if height is not None else max(rad * 2.0, sy)

        if shape_kind == "sphere":
            col_builder = r.Collider.ball(rad)
        elif shape_kind == "capsule":
            half_h = max(0.05, (h - 2.0 * rad) * 0.5)
            col_builder = r.Collider.capsule_y(half_h, rad)
        else:
            col_builder = r.Collider.cuboid(max(0.05, sx * 0.5), max(0.05, sy * 0.5), max(0.05, sz * 0.5))

        col_builder = col_builder.friction(float(friction)).restitution(float(restitution))
        if btype == "dynamic":
            col_builder = col_builder.mass(max(0.001, float(mass)))

        handle = world.add_body(rb_builder, colliders=[col_builder])
        self._entries[proc.id] = _Body3DEntry(proc=proc, handle=handle, body_type=btype)
        return handle

    def remove_body(self, proc_id: int) -> bool:
        entry = self._entries.pop(int(proc_id), None)
        if entry is None:
            return False
        if self._world is not None:
            try:
                self._world.remove_body(entry.handle)
            except Exception:
                pass
        return True

    def apply_impulse(self, proc_id: int, ix: float, iy: float, iz: float) -> bool:
        entry = self._entries.get(int(proc_id))
        if entry is None or self._world is None:
            return False
        rb = self._world.rigid_bodies.get(entry.handle)
        if rb is None:
            return False
        r = _require_rapier3d()
        rb.apply_impulse(r.Vec3(float(ix), float(iy), float(iz)), True)
        return True

    def set_velocity(self, proc_id: int, vx: float, vy: float, vz: float) -> bool:
        entry = self._entries.get(int(proc_id))
        if entry is None or self._world is None:
            return False
        rb = self._world.rigid_bodies.get(entry.handle)
        if rb is None:
            return False
        r = _require_rapier3d()
        rb.linvel = r.Vec3(float(vx), float(vy), float(vz))
        rb.wake_up(True)
        return True

    def get_velocity(self, proc_id: int) -> tuple[float, float, float]:
        entry = self._entries.get(int(proc_id))
        if entry is None or self._world is None:
            return (0.0, 0.0, 0.0)
        rb = self._world.rigid_bodies.get(entry.handle)
        if rb is None:
            return (0.0, 0.0, 0.0)
        lv = rb.linvel
        return (float(lv.x), float(lv.y), float(lv.z))

    def step(self, dt: float, scheduler: Scheduler | None = None) -> None:
        if self._world is None or not self._entries:
            return
        r = _require_rapier3d()

        dead_ids: list[int] = []
        for pid, entry in list(self._entries.items()):
            if scheduler is not None and scheduler.get(pid) is None:
                dead_ids.append(pid)
                continue
            if not entry.proc.alive:
                dead_ids.append(pid)
                continue
            if entry.body_type == "kinematic":
                rb = self._world.rigid_bodies.get(entry.handle)
                if rb is not None:
                    rb.set_next_kinematic_translation(
                        r.Vec3(float(entry.proc.x), float(entry.proc.y), float(entry.proc.z))
                    )
                    rb.set_next_kinematic_rotation(
                        r.Rotation3.from_euler_angles(
                            math.radians(float(entry.proc.rx)),
                            math.radians(float(entry.proc.ry)),
                            math.radians(float(entry.proc.rz)),
                        )
                    )

        for pid in dead_ids:
            self.remove_body(pid)

        if not self._entries:
            return

        self._world.integration_parameters.dt = max(1e-4, float(dt))
        self._world.step()

        for entry in self._entries.values():
            if entry.body_type == "dynamic":
                rb = self._world.rigid_bodies.get(entry.handle)
                if rb is None:
                    continue
                t = rb.translation
                entry.proc.x = float(t.x)
                entry.proc.y = float(t.y)
                entry.proc.z = float(t.z)
                rot = rb.rotation
                ea = rot.euler_angles() if callable(rot.euler_angles) else rot.euler_angles
                entry.proc.rx = math.degrees(float(ea[0]))
                entry.proc.ry = math.degrees(float(ea[1]))
                entry.proc.rz = math.degrees(float(ea[2]))

    def clear(self) -> None:
        for pid in list(self._entries.keys()):
            self.remove_body(pid)
        self._world = None
