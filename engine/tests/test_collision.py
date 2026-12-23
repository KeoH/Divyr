"""Tests for two-phase 2D collision (spatial hash grid + pixel-perfect CPU AlphaMask)."""

from divyr import (
    CollisionSystem,
    Process,
    Rect,
    Renderer,
    S_FREEZE,
    S_SLEEP,
    Scheduler,
    Surface,
    collision,
    create_fpg,
    frame,
    set_active_scheduler,
)
from divyr.collision import set_active_collision_system


def test_pixel_perfect_mask_collision_vs_bbox():
    fpg = create_fpg("coll_test")

    # 20x20 sprite with ONLY a small 4x4 opaque square in the top-left corner (0..4, 0..4)
    corner_tl = Surface((20, 20), (0, 0, 0, 0))
    corner_tl.fill((255, 0, 0, 255), Rect(0, 0, 4, 4))

    # 20x20 sprite with ONLY a small 4x4 opaque square in the bottom-right corner (16..20, 16..20)
    corner_br = Surface((20, 20), (0, 0, 0, 0))
    corner_br.fill((0, 255, 0, 255), Rect(16, 16, 4, 4))

    fpg.add_surface(1, corner_tl)
    fpg.add_surface(2, corner_br)

    sched = Scheduler()
    renderer = Renderer(width=200, height=200, scale=1, headless=True)
    renderer.init()
    csys = CollisionSystem(renderer, cell_size=32)

    set_active_scheduler(sched)
    set_active_collision_system(csys)
    try:
        class A(Process):
            def main(self):
                while True:
                    yield frame()

        class B(Process):
            def main(self):
                while True:
                    yield frame()

        a = A(x=50, y=50, fpg=fpg, graph=1)
        b = B(x=50, y=50, fpg=fpg, graph=2)

        # Bounding boxes overlap completely (same position), but opaque pixels do NOT!
        assert csys.check(a, B, sched) is None
        assert csys.check(a, b, sched) is None

        # Move B so its bottom-right opaque square overlaps A's top-left opaque square
        b.x = 34
        b.y = 34
        csys.invalidate()
        assert csys.check(a, B, sched) is b
        assert csys.check(a, b, sched) is b

        # SLEEPING processes do not collide
        sched.signal(b, S_SLEEP)
        csys.invalidate()
        assert csys.check(a, B, sched) is None

        # FROZEN processes still collide
        sched.signal(b, S_FREEZE)
        csys.invalidate()
        assert csys.check(a, B, sched) is b
    finally:
        set_active_collision_system(None)


def test_div_style_collision_inside_process():
    fpg = create_fpg("div_coll")
    box = Surface((12, 12), (255, 255, 255, 255))
    fpg.add_surface(1, box)

    sched = Scheduler()
    renderer = Renderer(width=200, height=200, scale=1, headless=True)
    renderer.init()
    csys = CollisionSystem(renderer, cell_size=32)

    hits: list[int] = []

    class Target(Process):
        def main(self):
            while True:
                yield frame()

    class Bullet(Process):
        def main(self):
            while True:
                hit = collision(Target)
                if hit is not None:
                    hits.append(hit.id)
                yield frame()

    set_active_scheduler(sched)
    set_active_collision_system(csys)
    try:
        t_far = Target(x=150, y=150, fpg=fpg, graph=1)
        t_near = Target(x=40, y=40, fpg=fpg, graph=1)
        Bullet(x=42, y=42, fpg=fpg, graph=1)

        sched.step()
        assert hits == [t_near.id]
        assert t_far.id not in hits
    finally:
        set_active_collision_system(None)


def test_rotated_scaled_and_flipped_alpha_mask_parity():
    """Verify pixel-perfect AlphaMask collision remains accurate under rotation, scale, and flip."""
    from divyr import FLAG_FLIP_H

    fpg = create_fpg("rot_scale_coll")

    # Asymmetric 24x8 horizontal bar: opaque only in right half [12..24, 2..6]
    bar = Surface((24, 8), (0, 0, 0, 0))
    bar.fill((255, 255, 255, 255), Rect(12, 2, 12, 4))
    dot = Surface((4, 4), (255, 0, 0, 255))
    fpg.add_surface(1, bar)
    fpg.add_surface(2, dot)

    sched = Scheduler()
    renderer = Renderer(width=200, height=200, scale=1, headless=True)
    renderer.init()
    csys = CollisionSystem(renderer, cell_size=32)

    class Bar(Process):
        def main(self):
            while True:
                yield frame()

    class Probe(Process):
        def main(self):
            while True:
                yield frame()

    set_active_scheduler(sched)
    set_active_collision_system(csys)
    try:
        b = Bar(x=100, y=100, fpg=fpg, graph=1)
        p = Probe(x=108, y=100, fpg=fpg, graph=2)

        # Unrotated: opaque region is +x (100..112), so probe at (108, 100) hits; (-x) misses
        assert csys.check(p, b, sched) is b
        p.x = 92
        csys.invalidate()
        assert csys.check(p, b, sched) is None

        # Flip H mirrors opaque half to -x (88..100) -> probe at (92, 100) now hits!
        b.flags = FLAG_FLIP_H
        csys.invalidate()
        assert csys.check(p, b, sched) is b

        # Reset flip, rotate +90 deg CCW -> opaque half points UP (-y: 88..100)
        b.flags = 0
        b.angle = 90.0
        p.x, p.y = 100, 92
        csys.invalidate()
        assert csys.check(p, b, sched) is b
        p.x, p.y = 100, 108
        csys.invalidate()
        assert csys.check(p, b, sched) is None

        # Scale 200% at angle=0 -> opaque right half reaches +24 px (x=100..124)
        b.angle = 0.0
        b.size = 200.0
        p.x, p.y = 120, 100
        csys.invalidate()
        assert csys.check(p, b, sched) is b
    finally:
        set_active_collision_system(None)
