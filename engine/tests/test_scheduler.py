"""Tests for Process hierarchy, Scheduler (`yield frame`), priority, and signals."""

import divyr
from divyr import (
    Process,
    ProcessState,
    S_FREEZE,
    S_FREEZE_TREE,
    S_KILL,
    S_KILL_TREE,
    S_SLEEP,
    S_SLEEP_TREE,
    S_WAKEUP,
    S_WAKEUP_TREE,
    Scheduler,
    frame,
    set_active_scheduler,
    signal,
)


def test_frame_percentage_scheduling():
    sched = Scheduler()
    counts = {"f100": 0, "f200": 0, "f50": 0, "f150": 0}

    class CounterProc(Process):
        def __init__(self, key: str, pct: float):
            super().__init__()
            self.key = key
            self.pct = pct

        def main(self):
            while True:
                counts[self.key] += 1
                yield frame(self.pct)

    set_active_scheduler(sched)
    CounterProc("f100", 100)
    CounterProc("f200", 200)
    CounterProc("f50", 50)
    CounterProc("f150", 150)

    # Step 6 frames
    for _ in range(6):
        sched.step()

    assert counts["f100"] == 6
    assert counts["f200"] == 3
    assert counts["f50"] == 12
    assert counts["f150"] == 4


def test_priority_execution_order():
    sched = Scheduler()
    order: list[str] = []

    class NamedProc(Process):
        def __init__(self, name: str, priority: int):
            super().__init__(priority=priority)
            self.name = name

        def main(self):
            order.append(self.name)
            yield frame()

    set_active_scheduler(sched)
    NamedProc("low", -10)
    NamedProc("mid", 0)
    NamedProc("high", 100)
    NamedProc("high2", 100)

    sched.step()
    assert order == ["high", "high2", "mid", "low"]


def test_process_hierarchy_links():
    sched = Scheduler()
    refs: dict[str, Process] = {}

    class Child(Process):
        def __init__(self, tag: str):
            super().__init__()
            self.tag = tag

        def main(self):
            while True:
                yield frame()

    class Parent(Process):
        def main(self):
            refs["c1"] = Child("c1")
            refs["c2"] = Child("c2")
            refs["c3"] = Child("c3")
            while True:
                yield frame()

    set_active_scheduler(sched)
    parent = Parent()
    sched.step()

    c1, c2, c3 = refs["c1"], refs["c2"], refs["c3"]
    assert c1.father is parent
    assert c2.father is parent
    assert c3.father is parent

    # `son` is newest child (c3); `bigbro` walks older; `smallbro` walks younger
    assert parent.son is c3
    assert c3.bigbro is c2
    assert c2.bigbro is c1
    assert c1.bigbro is None
    assert c1.smallbro is c2
    assert c2.smallbro is c3
    assert c3.smallbro is None
    assert parent.children == [c1, c2, c3]

    # Killing middle child keeps sibling links intact
    signal(c2, S_KILL)
    assert c2.state == ProcessState.DEAD
    assert c1.smallbro is c3
    assert c3.bigbro is c1
    assert parent.children == [c1, c3]


def test_signals_and_tree_signals():
    sched = Scheduler()
    killed_tags: list[str] = []

    class Node(Process):
        def __init__(self, tag: str):
            super().__init__()
            self.tag = tag
            self.ticks = 0

        def on_kill(self):
            killed_tags.append(self.tag)

        def main(self):
            while True:
                self.ticks += 1
                yield frame()

    class Root(Node):
        def main(self):
            self.child_a = Node("a")
            self.child_b = Node("b")
            while True:
                self.ticks += 1
                yield frame()

    set_active_scheduler(sched)
    root = Root("root")
    sched.step()  # spawns child_a and child_b
    a, b = root.child_a, root.child_b

    # Freeze tree: logic stops, still renderable
    affected = sched.signal(root, S_FREEZE_TREE)
    assert affected == 3
    assert root.state == ProcessState.FROZEN
    assert a.state == ProcessState.FROZEN
    assert b.state == ProcessState.FROZEN
    assert len(list(sched.iter_renderable())) == 3

    ticks_before = (root.ticks, a.ticks, b.ticks)
    sched.step()
    assert (root.ticks, a.ticks, b.ticks) == ticks_before

    # Sleep tree: logic stops, NOT renderable
    sched.signal(root, S_SLEEP_TREE)
    assert len(list(sched.iter_renderable())) == 0

    # Wakeup tree: resumes execution
    sched.signal(root, S_WAKEUP_TREE)
    assert root.state == ProcessState.ALIVE
    assert a.state == ProcessState.ALIVE
    sched.step()
    assert root.ticks == ticks_before[0] + 1
    assert a.ticks == ticks_before[1] + 1

    # Single S_SLEEP / S_FREEZE / S_WAKEUP
    sched.signal(a, S_SLEEP)
    assert a.state == ProcessState.SLEEPING
    assert b.state == ProcessState.ALIVE
    sched.signal(a, S_WAKEUP)
    assert a.state == ProcessState.ALIVE

    # Kill tree kills entire hierarchy
    sched.signal(root, S_KILL_TREE)
    assert sched.process_count == 0
    assert set(killed_tags) == {"root", "a", "b"}


def test_signal_by_class_and_midframe_kill():
    sched = Scheduler()

    class Enemy(Process):
        def main(self):
            while True:
                yield frame()

    class Killer(Process):
        def main(self):
            yield frame()
            signal(Enemy, S_KILL)
            yield frame()

    set_active_scheduler(sched)
    e1 = Enemy()
    e2 = Enemy()
    k = Killer()

    sched.step()
    assert sched.process_count == 3
    sched.step()
    assert e1.state == ProcessState.DEAD
    assert e2.state == ProcessState.DEAD
    assert k.state == ProcessState.ALIVE
    assert sched.process_count == 1
