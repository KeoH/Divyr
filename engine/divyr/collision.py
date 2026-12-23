"""Two-phase 2D collision system: spatial hash grid broad-phase + CPU bit-packed AlphaMask narrow-phase."""

from __future__ import annotations

import math
from collections import defaultdict
from dataclasses import dataclass
from typing import TYPE_CHECKING, Iterable

from .backends.base import AlphaMask, Rect
from .process import Process, ProcessState

if TYPE_CHECKING:
    from .renderer import Renderer
    from .scheduler import Scheduler


@dataclass(slots=True)
class _ColliderEntry:
    proc: Process
    rect: Rect
    mask: AlphaMask


class SpatialHashGrid:
    """Uniform 2D spatial hash grid for fast broad-phase collision queries."""

    def __init__(self, cell_size: int = 64) -> None:
        self.cell_size = max(8, int(cell_size))
        self._cells: dict[tuple[int, int], list[_ColliderEntry]] = defaultdict(list)

    def clear(self) -> None:
        self._cells.clear()

    def _cell_range(self, rect: Rect) -> tuple[int, int, int, int]:
        cs = self.cell_size
        min_cx = math.floor(rect.left / cs)
        max_cx = math.floor((rect.right - 1) / cs) if rect.width > 0 else min_cx
        min_cy = math.floor(rect.top / cs)
        max_cy = math.floor((rect.bottom - 1) / cs) if rect.height > 0 else min_cy
        return (min_cx, max_cx, min_cy, max_cy)

    def insert(self, entry: _ColliderEntry) -> None:
        min_cx, max_cx, min_cy, max_cy = self._cell_range(entry.rect)
        for cx in range(min_cx, max_cx + 1):
            for cy in range(min_cy, max_cy + 1):
                self._cells[(cx, cy)].append(entry)

    def query(self, rect: Rect) -> list[_ColliderEntry]:
        min_cx, max_cx, min_cy, max_cy = self._cell_range(rect)
        seen: set[int] = set()
        results: list[_ColliderEntry] = []
        for cx in range(min_cx, max_cx + 1):
            for cy in range(min_cy, max_cy + 1):
                bucket = self._cells.get((cx, cy))
                if not bucket:
                    continue
                for entry in bucket:
                    pid = entry.proc.id
                    if pid not in seen:
                        seen.add(pid)
                        results.append(entry)
        return results


class CollisionSystem:
    """Two-phase 2D collision detector sharing the Renderer's cached transformed `AlphaMask`s."""

    def __init__(self, renderer: Renderer, cell_size: int = 64) -> None:
        self.renderer = renderer
        self.grid = SpatialHashGrid(cell_size=cell_size)
        self._entries: dict[int, _ColliderEntry] = {}
        self._dirty = True

    def invalidate(self) -> None:
        self._dirty = True

    def _build_entry(self, proc: Process) -> _ColliderEntry | None:
        if proc.state not in (ProcessState.ALIVE, ProcessState.FROZEN):
            return None
        info = self.renderer.get_process_draw_info(proc, need_mask=True)
        if info is None:
            return None
        cached, blit_x, blit_y = info
        if cached.mask is None:
            return None
        w, h = cached.surface.get_size()
        rect = Rect(round(blit_x), round(blit_y), w, h)
        return _ColliderEntry(proc=proc, rect=rect, mask=cached.mask)

    def rebuild(self, processes: Iterable[Process]) -> None:
        """Rebuild the spatial hash grid from the current set of collidable processes."""
        self.grid.clear()
        self._entries.clear()
        for proc in processes:
            entry = self._build_entry(proc)
            if entry is not None:
                self._entries[proc.id] = entry
                self.grid.insert(entry)
        self._dirty = False

    def _mask_overlap(self, a: _ColliderEntry, b: _ColliderEntry) -> bool:
        if not a.rect.colliderect(b.rect):
            return False
        offset = (b.rect.left - a.rect.left, b.rect.top - a.rect.top)
        return a.mask.overlap(b.mask, offset) is not None

    def check(
        self,
        source: Process,
        target: type[Process] | Process | None,
        scheduler: Scheduler,
    ) -> Process | None:
        """Check if `source` collides with `target` (a Process class, instance, or None for any).

        Returns the first colliding `Process` instance, or `None`.
        """
        if source.state not in (ProcessState.ALIVE, ProcessState.FROZEN):
            return None

        src_entry = self._build_entry(source)
        if src_entry is None:
            return None

        if isinstance(target, Process):
            if target is source or target.state not in (ProcessState.ALIVE, ProcessState.FROZEN):
                return None
            tgt_entry = self._build_entry(target)
            if tgt_entry is None:
                return None
            return target if self._mask_overlap(src_entry, tgt_entry) else None

        if self._dirty:
            self.rebuild(scheduler.iter_collidable())

        candidates = self.grid.query(src_entry.rect)
        for cand in candidates:
            other = cand.proc
            if other is source or other.state not in (ProcessState.ALIVE, ProcessState.FROZEN):
                continue
            if target is not None and not isinstance(other, target):
                continue
            fresh_cand = self._build_entry(other)
            if fresh_cand is not None and self._mask_overlap(src_entry, fresh_cand):
                return other

        return None


_active_collision_system: CollisionSystem | None = None


def set_active_collision_system(system: CollisionSystem | None) -> CollisionSystem | None:
    global _active_collision_system
    prev = _active_collision_system
    _active_collision_system = system
    return prev


def get_active_collision_system() -> CollisionSystem | None:
    return _active_collision_system


def collision(
    source_or_target: Process | type[Process] | None,
    target: type[Process] | Process | None = None,
) -> Process | None:
    """Check pixel-perfect 2D collision.

    Supports both:
        - `collision(Enemy)` inside a `Process.main()` (uses currently executing process as source).
        - `collision(self, Enemy)` or `self.collision(Enemy)` (explicit source process).
        - `collision(self, other_instance)` (instance-to-instance check).
    """
    from .scheduler import get_active_scheduler

    sched = get_active_scheduler()
    system = get_active_collision_system()
    if sched is None or system is None:
        return None

    if target is None and not isinstance(source_or_target, Process):
        src = sched.current_process
        if src is None:
            return None
        return system.check(src, source_or_target, sched)

    if isinstance(source_or_target, Process):
        return system.check(source_or_target, target, sched)

    return None
