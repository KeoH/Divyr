"""3D collision system: 3D spatial hash grid, Box/Sphere/Capsule overlap, raycast, and ground height."""

from __future__ import annotations

import math
from collections import defaultdict
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Iterable

from .math3d import AABB, Ray, Vec3
from .process import Process, ProcessState

if TYPE_CHECKING:
    from .process3d import Process3D
    from .scheduler import Scheduler


@dataclass(slots=True)
class BoxCollider:
    """Axis-aligned box collider centered at `(proc.x, proc.y, proc.z) + offset`."""

    size: tuple[float, float, float] = (1.0, 1.0, 1.0)
    offset: tuple[float, float, float] = (0.0, 0.0, 0.0)
    is_trigger: bool = False


@dataclass(slots=True)
class SphereCollider:
    """Sphere collider centered at `(proc.x, proc.y, proc.z) + offset`."""

    radius: float = 0.5
    offset: tuple[float, float, float] = (0.0, 0.0, 0.0)
    is_trigger: bool = False


@dataclass(slots=True)
class CapsuleCollider:
    """Vertical capsule collider centered at `(proc.x, proc.y, proc.z) + offset`."""

    radius: float = 0.4
    height: float = 1.6
    offset: tuple[float, float, float] = (0.0, 0.0, 0.0)
    is_trigger: bool = False


Collider3D = BoxCollider | SphereCollider | CapsuleCollider


@dataclass(slots=True)
class StaticCollider3D:
    """Immovable world-space AABB collider (e.g. parsed from `.glb` `collider_*` nodes)."""

    name: str
    aabb: AABB
    layer: int = 1
    tag: str = "world"


@dataclass(slots=True)
class RaycastHit:
    """Result of a 3D raycast query."""

    distance: float
    point: Vec3
    normal: Vec3
    process: Process3D | None = None
    static_collider: StaticCollider3D | None = None


@dataclass(slots=True)
class _DynamicColliderEntry:
    proc: Process3D
    aabb: AABB
    collider: Collider3D
    center: Vec3


def _world_collider_aabb(proc: Process3D) -> tuple[AABB, Vec3, Collider3D] | None:
    col = proc.collider
    if col is None:
        return None
    ox, oy, oz = col.offset
    cx = proc.x + ox * proc.scale_x
    cy = proc.y + oy * proc.scale_y
    cz = proc.z + oz * proc.scale_z
    center = Vec3(cx, cy, cz)

    if isinstance(col, BoxCollider):
        sx = abs(col.size[0] * proc.scale_x)
        sy = abs(col.size[1] * proc.scale_y)
        sz = abs(col.size[2] * proc.scale_z)
        return (AABB.from_center_size(center, Vec3(sx, sy, sz)), center, col)

    if isinstance(col, SphereCollider):
        max_s = max(abs(proc.scale_x), abs(proc.scale_y), abs(proc.scale_z))
        r = abs(col.radius) * max_s
        return (AABB.from_center_size(center, Vec3(r * 2.0, r * 2.0, r * 2.0)), center, col)

    # CapsuleCollider
    r = abs(col.radius) * max(abs(proc.scale_x), abs(proc.scale_z))
    h = max(r * 2.0, abs(col.height) * abs(proc.scale_y))
    return (AABB.from_center_size(center, Vec3(r * 2.0, h, r * 2.0)), center, col)


def _sphere_vs_aabb(center: Vec3, radius: float, aabb: AABB) -> bool:
    qx = max(aabb.min_point.x, min(center.x, aabb.max_point.x))
    qy = max(aabb.min_point.y, min(center.y, aabb.max_point.y))
    qz = max(aabb.min_point.z, min(center.z, aabb.max_point.z))
    dx = center.x - qx
    dy = center.y - qy
    dz = center.z - qz
    return (dx * dx + dy * dy + dz * dz) <= (radius * radius)


def _entries_overlap(a: _DynamicColliderEntry, b: _DynamicColliderEntry) -> bool:
    if not a.aabb.intersects(b.aabb):
        return False

    ca, cb = a.collider, b.collider
    if isinstance(ca, SphereCollider) and isinstance(cb, SphereCollider):
        ra = a.aabb.half_extents.x
        rb = b.aabb.half_extents.x
        d = a.center - b.center
        return d.length_sq() <= (ra + rb) ** 2

    if isinstance(ca, SphereCollider):
        return _sphere_vs_aabb(a.center, a.aabb.half_extents.x, b.aabb)

    if isinstance(cb, SphereCollider):
        return _sphere_vs_aabb(b.center, b.aabb.half_extents.x, a.aabb)

    if isinstance(ca, CapsuleCollider) and isinstance(cb, CapsuleCollider):
        # Vertical cylinder/capsule check
        ra = a.aabb.half_extents.x
        rb = b.aabb.half_extents.x
        dx = a.center.x - b.center.x
        dz = a.center.z - b.center.z
        return (dx * dx + dz * dz) <= (ra + rb) ** 2

    return True


class SpatialHashGrid3D:
    """Uniform 3D spatial hash grid for fast 3D broad-phase collision queries."""

    def __init__(self, cell_size: float = 4.0) -> None:
        self.cell_size = max(0.5, float(cell_size))
        self._cells: dict[tuple[int, int, int], list[_DynamicColliderEntry]] = defaultdict(list)

    def clear(self) -> None:
        self._cells.clear()

    def _cell_range(self, aabb: AABB) -> tuple[int, int, int, int, int, int]:
        cs = self.cell_size
        return (
            math.floor(aabb.min_point.x / cs),
            math.floor(aabb.max_point.x / cs),
            math.floor(aabb.min_point.y / cs),
            math.floor(aabb.max_point.y / cs),
            math.floor(aabb.min_point.z / cs),
            math.floor(aabb.max_point.z / cs),
        )

    def insert(self, entry: _DynamicColliderEntry) -> None:
        x0, x1, y0, y1, z0, z1 = self._cell_range(entry.aabb)
        for cx in range(x0, x1 + 1):
            for cy in range(y0, y1 + 1):
                for cz in range(z0, z1 + 1):
                    self._cells[(cx, cy, cz)].append(entry)

    def query(self, aabb: AABB) -> list[_DynamicColliderEntry]:
        x0, x1, y0, y1, z0, z1 = self._cell_range(aabb)
        seen: set[int] = set()
        results: list[_DynamicColliderEntry] = []
        for cx in range(x0, x1 + 1):
            for cy in range(y0, y1 + 1):
                for cz in range(z0, z1 + 1):
                    bucket = self._cells.get((cx, cy, cz))
                    if not bucket:
                        continue
                    for entry in bucket:
                        pid = entry.proc.id
                        if pid not in seen:
                            seen.add(pid)
                            results.append(entry)
        return results


class CollisionSystem3D:
    """Two-phase 3D collision & raycast engine for dynamic `Process3D`s and static world colliders."""

    def __init__(self, cell_size: float = 4.0) -> None:
        self.grid = SpatialHashGrid3D(cell_size=cell_size)
        self._entries: dict[int, _DynamicColliderEntry] = {}
        self.static_colliders: list[StaticCollider3D] = []
        self._dirty = True
        self.recent_rays: list[tuple[Vec3, Vec3, bool]] = []

    def invalidate(self) -> None:
        self._dirty = True
        self.recent_rays.clear()

    def clear_static(self) -> None:
        self.static_colliders.clear()

    def add_static_collider(
        self,
        aabb: AABB,
        name: str = "collider",
        *,
        layer: int = 1,
        tag: str = "world",
    ) -> StaticCollider3D:
        sc = StaticCollider3D(name=name, aabb=aabb, layer=int(layer), tag=tag)
        self.static_colliders.append(sc)
        return sc

    def _build_entry(self, proc: Process) -> _DynamicColliderEntry | None:
        from .process3d import Process3D

        if not isinstance(proc, Process3D):
            return None
        if proc.state not in (ProcessState.ALIVE, ProcessState.FROZEN):
            return None
        built = _world_collider_aabb(proc)
        if built is None:
            return None
        aabb, center, col = built
        return _DynamicColliderEntry(proc=proc, aabb=aabb, collider=col, center=center)

    def rebuild(self, processes: Iterable[Process]) -> None:
        self.grid.clear()
        self._entries.clear()
        for proc in processes:
            entry = self._build_entry(proc)
            if entry is not None:
                self._entries[proc.id] = entry
                self.grid.insert(entry)
        self._dirty = False

    def check(
        self,
        source: Process3D,
        target: type[Process3D] | Process3D | None,
        scheduler: Scheduler,
    ) -> Process3D | None:
        src_entry = self._build_entry(source)
        if src_entry is None:
            return None

        if isinstance(target, Process):
            if target is source:
                return None
            tgt_entry = self._build_entry(target)
            if tgt_entry is None:
                return None
            if not (source.collision_mask & tgt_entry.proc.collision_layer):
                return None
            return tgt_entry.proc if _entries_overlap(src_entry, tgt_entry) else None

        if self._dirty:
            self.rebuild(scheduler.iter_collidable())

        for cand in self.grid.query(src_entry.aabb):
            other = cand.proc
            if other is source or other.state not in (ProcessState.ALIVE, ProcessState.FROZEN):
                continue
            if target is not None and not isinstance(other, target):
                continue
            if not (source.collision_mask & other.collision_layer):
                continue
            fresh = self._build_entry(other)
            if fresh is not None and _entries_overlap(src_entry, fresh):
                return other
        return None

    def collides_static(
        self,
        aabb: AABB,
        *,
        layer_mask: int = 0xFFFFFFFF,
    ) -> StaticCollider3D | None:
        for sc in self.static_colliders:
            if not (layer_mask & sc.layer):
                continue
            if aabb.intersects(sc.aabb):
                return sc
        return None

    def raycast(
        self,
        origin: Vec3 | Iterable[float],
        direction: Vec3 | Iterable[float],
        max_distance: float = 100.0,
        *,
        scheduler: Scheduler | None = None,
        target_type: type[Process3D] | None = None,
        include_static: bool = True,
        layer_mask: int = 0xFFFFFFFF,
        ignore: Process3D | None = None,
    ) -> RaycastHit | None:
        ray = Ray(Vec3.from_any(origin), Vec3.from_any(direction))
        best_dist = float(max_distance)
        best_hit: RaycastHit | None = None

        if include_static:
            for sc in self.static_colliders:
                if not (layer_mask & sc.layer):
                    continue
                res = ray.intersects_aabb(sc.aabb)
                if res is not None:
                    dist, normal = res
                    if 0.0 <= dist <= best_dist:
                        best_dist = dist
                        best_hit = RaycastHit(
                            distance=dist,
                            point=ray.at(dist),
                            normal=normal,
                            process=None,
                            static_collider=sc,
                        )

        if scheduler is not None:
            for proc in scheduler.iter_collidable():
                if proc is ignore:
                    continue
                entry = self._build_entry(proc)
                if entry is None:
                    continue
                if target_type is not None and not isinstance(entry.proc, target_type):
                    continue
                if not (layer_mask & entry.proc.collision_layer):
                    continue
                if isinstance(entry.collider, SphereCollider):
                    res = ray.intersects_sphere(entry.center, entry.aabb.half_extents.x)
                else:
                    res = ray.intersects_aabb(entry.aabb)
                if res is not None:
                    dist, normal = res
                    if 0.0 <= dist <= best_dist:
                        best_dist = dist
                        best_hit = RaycastHit(
                            distance=dist,
                            point=ray.at(dist),
                            normal=normal,
                            process=entry.proc,
                            static_collider=None,
                        )

        end_pt = best_hit.point if best_hit is not None else ray.at(float(max_distance))
        self.recent_rays.append((ray.origin, end_pt, best_hit is not None))
        return best_hit

    def ground_height_below(
        self,
        x: float,
        y: float,
        z: float,
        *,
        max_distance: float = 20.0,
        scheduler: Scheduler | None = None,
        ignore: Process3D | None = None,
        layer_mask: int = 0xFFFFFFFF,
    ) -> float | None:
        """Cast a vertical downward ray from `(x, y + 0.05, z)` to find the ground Y below."""
        hit = self.raycast(
            origin=Vec3(float(x), float(y) + 0.05, float(z)),
            direction=Vec3(0.0, -1.0, 0.0),
            max_distance=float(max_distance) + 0.05,
            scheduler=scheduler,
            include_static=True,
            layer_mask=layer_mask,
            ignore=ignore,
        )
        if hit is None:
            return None
        return float(hit.point.y)


_active_collision_system_3d: CollisionSystem3D | None = None


def set_active_collision_system_3d(system: CollisionSystem3D | None) -> CollisionSystem3D | None:
    global _active_collision_system_3d
    prev = _active_collision_system_3d
    _active_collision_system_3d = system
    return prev


def get_active_collision_system_3d() -> CollisionSystem3D | None:
    return _active_collision_system_3d


def collision_3d(
    source_or_target: Process3D | type[Process3D] | None,
    target: type[Process3D] | Process3D | None = None,
) -> Process3D | None:
    """Check 3D collision (DIV-style `collision_3d(Enemy)` or `collision_3d(self, Enemy)`)."""
    from .process3d import Process3D
    from .scheduler import get_active_scheduler

    sched = get_active_scheduler()
    csys = get_active_collision_system_3d()
    if sched is None or csys is None:
        return None

    if target is None and not isinstance(source_or_target, Process3D):
        src = sched.current_process
        if not isinstance(src, Process3D):
            return None
        return csys.check(src, source_or_target, sched)

    if isinstance(source_or_target, Process3D):
        return csys.check(source_or_target, target, sched)

    return None


def raycast(
    origin: Vec3 | Iterable[float],
    direction: Vec3 | Iterable[float],
    max_distance: float = 100.0,
    *,
    target_type: type[Process3D] | None = None,
    include_static: bool = True,
    layer_mask: int = 0xFFFFFFFF,
    ignore: Process3D | None = None,
) -> RaycastHit | None:
    """Cast a 3D ray against static world colliders and dynamic `Process3D` colliders."""
    from .scheduler import get_active_scheduler

    csys = get_active_collision_system_3d()
    if csys is None:
        return None
    return csys.raycast(
        origin,
        direction,
        max_distance=max_distance,
        scheduler=get_active_scheduler(),
        target_type=target_type,
        include_static=include_static,
        layer_mask=layer_mask,
        ignore=ignore,
    )


def ground_height_below(
    x: float,
    y: float,
    z: float,
    max_distance: float = 20.0,
    *,
    ignore: Process3D | None = None,
) -> float | None:
    """Return highest ground Y directly beneath `(x, y, z)` within `max_distance`, or None."""
    from .scheduler import get_active_scheduler

    csys = get_active_collision_system_3d()
    if csys is None:
        return None
    return csys.ground_height_below(
        x,
        y,
        z,
        max_distance=max_distance,
        scheduler=get_active_scheduler(),
        ignore=ignore,
    )
