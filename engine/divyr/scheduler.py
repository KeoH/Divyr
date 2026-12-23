"""Coroutine/generator scheduler for DIV-style processes."""

from __future__ import annotations

import inspect
from typing import Iterable

from .process import FrameYield, Process, ProcessState, Signal

_active_scheduler: Scheduler | None = None

MAX_SUBSTEPS_PER_FRAME = 1000


def get_active_scheduler() -> Scheduler | None:
    """Return the currently active Scheduler, if any."""
    return _active_scheduler


def set_active_scheduler(scheduler: Scheduler | None) -> Scheduler | None:
    """Set the active Scheduler and return the previous one."""
    global _active_scheduler
    prev = _active_scheduler
    _active_scheduler = scheduler
    return prev


class Scheduler:
    """Manages process lifecycle, hierarchy, signals, and `yield frame()` scheduling."""

    def __init__(self) -> None:
        self._next_id: int = 1
        self._processes: dict[int, Process] = {}
        self._current_process: Process | None = None
        self.frame_number: int = 0

    @property
    def current_process(self) -> Process | None:
        return self._current_process

    @property
    def processes(self) -> list[Process]:
        """Return all non-dead processes."""
        return [p for p in self._processes.values() if p.state != ProcessState.DEAD]

    @property
    def process_count(self) -> int:
        return sum(1 for p in self._processes.values() if p.state != ProcessState.DEAD)

    def get(self, process_id: int) -> Process | None:
        proc = self._processes.get(process_id)
        if proc is not None and proc.state == ProcessState.DEAD:
            return None
        return proc

    def spawn(self, proc: Process, father: Process | None = None) -> Process:
        """Register a process in the scheduler and link it into the process tree."""
        if proc._scheduler is self and proc.id in self._processes:
            return proc

        proc_id = self._next_id
        self._next_id += 1
        proc.id = proc_id
        proc._scheduler = self
        proc.state = ProcessState.ALIVE
        proc._frame_debt = 0.0
        proc._started = False
        proc._generator = None

        parent = father if father is not None else self._current_process
        if parent is not None and parent.state != ProcessState.DEAD:
            proc.father = parent
            old_son = parent.son
            if old_son is not None:
                old_son.smallbro = proc
                proc.bigbro = old_son
            parent.son = proc

        self._processes[proc_id] = proc
        return proc

    def _unlink(self, proc: Process) -> None:
        """Remove `proc` from its father/sibling doubly-linked list."""
        father = proc.father
        big = proc.bigbro
        small = proc.smallbro

        if big is not None:
            big.smallbro = small
        if small is not None:
            small.bigbro = big
        if father is not None and father.son is proc:
            father.son = big

        # Reparent surviving children to root (father=None) so they aren't orphaned with dead links
        child = proc.son
        while child is not None:
            prev_bro = child.bigbro
            child.father = None
            child.bigbro = None
            child.smallbro = None
            child = prev_bro

        proc.father = None
        proc.son = None
        proc.bigbro = None
        proc.smallbro = None

    def _kill_single(self, proc: Process) -> bool:
        if proc.state == ProcessState.DEAD:
            return False
        proc.state = ProcessState.DEAD
        if proc._generator is not None:
            try:
                proc._generator.close()
            except Exception:
                pass
            proc._generator = None
        try:
            proc.on_kill()
        except Exception:
            pass
        self._unlink(proc)
        self._processes.pop(proc.id, None)
        return True

    def _collect_tree(self, root: Process) -> list[Process]:
        """Collect `root` and all descendants (pre-order)."""
        result: list[Process] = []
        stack: list[Process] = [root]
        seen: set[int] = set()
        while stack:
            node = stack.pop()
            if node.id in seen or node.state == ProcessState.DEAD:
                continue
            seen.add(node.id)
            result.append(node)
            # Push children so they are visited
            for child in reversed(node.children):
                stack.append(child)
        return result

    def _apply_signal_ids(self, proc: Process, sig: Signal) -> list[int]:
        if proc.state == ProcessState.DEAD:
            return []

        if sig == Signal.S_KILL:
            pid = proc.id
            return [pid] if self._kill_single(proc) else []
        if sig == Signal.S_SLEEP:
            proc.state = ProcessState.SLEEPING
            return [proc.id]
        if sig == Signal.S_FREEZE:
            proc.state = ProcessState.FROZEN
            return [proc.id]
        if sig == Signal.S_WAKEUP:
            if proc.state in (ProcessState.SLEEPING, ProcessState.FROZEN):
                proc.state = ProcessState.ALIVE
            return [proc.id]

        if sig in (
            Signal.S_KILL_TREE,
            Signal.S_SLEEP_TREE,
            Signal.S_FREEZE_TREE,
            Signal.S_WAKEUP_TREE,
        ):
            tree = self._collect_tree(proc)
            base_map = {
                Signal.S_KILL_TREE: Signal.S_KILL,
                Signal.S_SLEEP_TREE: Signal.S_SLEEP,
                Signal.S_FREEZE_TREE: Signal.S_FREEZE,
                Signal.S_WAKEUP_TREE: Signal.S_WAKEUP,
            }
            base_sig = base_map[sig]
            affected: list[int] = []
            # For S_KILL_TREE, kill children before parents (post-order) so tree stays intact during traversal
            targets = list(reversed(tree)) if base_sig == Signal.S_KILL else tree
            for node in targets:
                affected.extend(self._apply_signal_ids(node, base_sig))
            return affected

        return []

    def signal_ids(self, target: Process | int | type[Process], sig: Signal | str) -> list[int]:
        """Send `sig` to a process, process ID, or Process subclass and return affected IDs."""
        if isinstance(sig, str):
            try:
                sig_enum = Signal(sig)
            except ValueError:
                raise ValueError(f"Unknown signal: {sig!r}") from None
        else:
            sig_enum = sig

        if isinstance(target, Process):
            return self._apply_signal_ids(target, sig_enum)

        if isinstance(target, int):
            proc = self.get(target)
            if proc is None:
                return []
            return self._apply_signal_ids(proc, sig_enum)

        if isinstance(target, type) and issubclass(target, Process):
            matches = [
                p
                for p in list(self._processes.values())
                if p.state != ProcessState.DEAD and isinstance(p, target)
            ]
            affected: list[int] = []
            for p in matches:
                affected.extend(self._apply_signal_ids(p, sig_enum))
            return affected

        raise TypeError(f"Invalid signal target: {target!r}")

    def signal(self, target: Process | int | type[Process], sig: Signal | str) -> int:
        """Send `sig` to a process instance, process ID, or all instances of a Process subclass."""
        return len(self.signal_ids(target, sig))

    def step(self) -> None:
        """Advance all ALIVE processes by one logical frame, ordered by priority."""
        self.frame_number += 1
        prev_active = set_active_scheduler(self)
        try:
            # Snapshot alive processes sorted by priority descending, then ID ascending
            ordered = sorted(
                (p for p in self._processes.values() if p.state == ProcessState.ALIVE),
                key=lambda p: (-p.priority, p.id),
            )

            for proc in ordered:
                if proc.state != ProcessState.ALIVE:
                    continue

                if proc._flash_frames > 0:
                    proc._flash_frames -= 1

                proc._frame_debt -= 100.0
                substeps = 0

                while proc._frame_debt < 0.0 and proc.state == ProcessState.ALIVE:
                    substeps += 1
                    if substeps > MAX_SUBSTEPS_PER_FRAME:
                        proc._frame_debt = 0.0
                        break

                    self._current_process = proc
                    try:
                        if not proc._started:
                            proc._started = True
                            result = proc.main()
                            if inspect.isgenerator(result):
                                proc._generator = result
                            else:
                                # Non-generator main() runs once and exits
                                self._kill_single(proc)
                                break

                        if proc._generator is None:
                            self._kill_single(proc)
                            break

                        yielded = next(proc._generator)
                    except StopIteration:
                        self._kill_single(proc)
                        break
                    finally:
                        self._current_process = None

                    if proc.state != ProcessState.ALIVE:
                        break

                    if isinstance(yielded, FrameYield):
                        pct = yielded.percentage
                    elif isinstance(yielded, (int, float)):
                        pct = float(yielded)
                    else:
                        pct = 100.0

                    if pct <= 0.0:
                        pct = 100.0

                    proc._last_frame_percent = pct
                    proc._frame_debt += pct
        finally:
            self._current_process = None
            set_active_scheduler(prev_active)

    def iter_renderable(self) -> Iterable[Process]:
        """Return processes that should be rendered (ALIVE and FROZEN, not SLEEPING/DEAD)."""
        return (
            p
            for p in self._processes.values()
            if p.state in (ProcessState.ALIVE, ProcessState.FROZEN)
        )

    def iter_renderable_2d(self) -> Iterable[Process]:
        """Return renderable 2D `Process` instances (excluding `Process3D`)."""
        from .process3d import Process3D

        return (p for p in self.iter_renderable() if not isinstance(p, Process3D))

    def iter_renderable_3d(self) -> Iterable[Process]:
        """Return renderable `Process3D` instances."""
        from .process3d import Process3D

        return (p for p in self.iter_renderable() if isinstance(p, Process3D))

    def iter_collidable(self) -> Iterable[Process]:
        """Return processes that participate in collisions (ALIVE and FROZEN)."""
        return self.iter_renderable()

    def get_root_processes(self) -> list[Process]:
        """Return top-level processes (those without an active father) ordered by ID."""
        return sorted(
            (
                p
                for p in self._processes.values()
                if p.state != ProcessState.DEAD and p.father is None
            ),
            key=lambda p: p.id,
        )

    def get_process_tree(self) -> list[dict]:
        """Return flat list of ProcessSummary dicts ordered by ID matching protocol/schema.json."""
        return [
            p.to_summary_dict()
            for p in sorted(
                (p for p in self._processes.values() if p.state != ProcessState.DEAD),
                key=lambda p: p.id,
            )
        ]

    def clear(self) -> None:
        """Kill and remove all processes."""
        for proc in list(self._processes.values()):
            self._kill_single(proc)
        self._processes.clear()
        self.frame_number = 0
