"""Tests for Phase 4: VFX, Post-Processing, ParticleEmitter, Hit-Stop, Camera Shake, Tweens, Lighting2D, and pymunk/rapier3d Physics."""

from __future__ import annotations

import json
import math
from pathlib import Path

import pytest

import divyr
from divyr import (
    EASING_FUNCTIONS,
    POST_EFFECT_SHADERS,
    Camera,
    Camera3D,
    Light3D,
    ParticleEmitter,
    Process,
    Process3D,
    Runtime,
    S_KILL,
    Surface,
    add_effect,
    add_light_2d,
    camera_shake,
    clear_effects,
    clear_lights_2d,
    create_fpg,
    frame,
    get_effects,
    hit_stop,
    load_fpg,
    remove_effect,
    set_ambient_2d,
    set_camera_3d,
    set_physics_gravity_2d,
    set_physics_gravity_3d,
    signal,
    tween,
)
from divyr.backends.base import bundled_shader_path


def test_builtin_vfx_shaders_present():
    expected = [
        "alpha_cutout.fs",
        "lighting.vs",
        "lighting.fs",
        "bloom.fs",
        "crt.fs",
        "vignette.fs",
        "chromatic_aberration.fs",
        "cel_shading.fs",
        "dof.fs",
        "hit_flash.fs",
        "palette_swap.fs",
        "lightmap_2d.fs",
    ]
    for fname in expected:
        p = bundled_shader_path(fname)
        assert p.is_file(), f"Missing bundled shader: {fname}"
        txt = p.read_text(encoding="utf-8")
        assert "#version 330" in txt


def test_post_process_stack_and_lighting2d_and_normal_map(tmp_path: Path):
    # Verify normal_map parsing in .dfpg atlas.json
    dfpg = tmp_path / "lit.dfpg"
    dfpg.mkdir()
    Surface((8, 8), (200, 50, 50, 255)).save(dfpg / "hero.png")
    Surface((8, 8), (128, 128, 255, 255)).save(dfpg / "hero_n.png")
    (dfpg / "atlas.json").write_text(
        json.dumps(
            {
                "version": "1.0",
                "name": "lit",
                "graphs": [
                    {
                        "id": 1,
                        "alias": "hero",
                        "image": "hero.png",
                        "normal_map": "hero_n.png",
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    fpg = load_fpg(dfpg)
    assert fpg["hero"].normal_map is not None
    assert fpg["hero"].normal_map.get_at((2, 2))[:3] == (128, 128, 255)

    # Light3D shadow fields
    sun = Light3D(kind="directional", cast_shadows=True, shadow_bias=0.004)
    assert sun.cast_shadows is True
    assert math.isclose(sun.shadow_bias, 0.004)

    # Post-processing + Lighting2D on Runtime
    effects_seen: list[list[str]] = []

    def setup():
        add_effect("vignette", intensity=0.5)
        add_effect("bloom", intensity=0.6, threshold=0.7)
        effects_seen.append(get_effects())
        assert remove_effect("bloom") is True
        effects_seen.append(get_effects())
        set_ambient_2d((30, 30, 50))
        lt = add_light_2d(80, 60, radius=90, color=(255, 220, 150), intensity=1.2)
        assert lt is not None

    rt = divyr.run(setup, width=160, height=120, headless=True, max_frames=2)
    assert effects_seen == [["vignette", "bloom"], ["vignette"]]
    assert rt.lighting_2d.count == 1
    assert rt.lighting_2d.ambient_color == (30, 30, 50)
    with pytest.raises(ValueError):
        rt.vfx.post_process.add("nonexistent_fx")
    clear_effects()
    clear_lights_2d()


def test_flash_palette_swap_particles_hitstop_shake_and_tween():
    fpg = create_fpg("vfx_test")
    fpg.add_surface(1, Surface((10, 10), (200, 10, 10, 255)), alias="red_box")

    ticks: list[int] = []
    tween_samples: list[float] = []
    cam_shake_observed: list[bool] = []
    emitter_counts: list[int] = []

    class Actor(Process):
        def __init__(self) -> None:
            super().__init__(x=40.0, y=40.0, fpg=fpg, graph="red_box")
            self.counter = 0

        def main(self):
            # Palette swap red -> blue and verify pixel on frame 1
            self.palette_swap({(200, 10, 10): (20, 40, 240)})
            yield frame()
            # Trigger white hit-flash for 3 frames
            self.flash(frames=3, color=(255, 255, 255))
            yield frame()
            # Tween x from 40 -> 120 over 4 frames
            yield from self.tween("x", 120.0, 4, ease="ease_out_quad")
            tween_samples.append(self.x)
            # Trigger hit-stop for 2 frames + camera shake
            hit_stop(2)
            camera_shake(3.0, 5, decay=0.85)
            while True:
                self.counter += 1
                ticks.append(self.counter)
                yield frame()

    rt = Runtime(width=160, height=120, fps=60, headless=True, clear_color=(0, 0, 0))
    prev_rt = divyr.runtime._active_runtime
    prev_sched = divyr.set_active_scheduler(rt.scheduler)
    divyr.runtime._active_runtime = rt
    try:
        rt.init()
        cam3d = Camera3D(position=(0, 3, 8), target=(0, 0, 0))
        set_camera_3d(cam3d)
        cam2d = Camera(width=160, height=120)
        cam2d.shake(4.0, 3)
        cam2d.update()
        cam_shake_observed.append(cam2d._shake.active or (cam2d.render_x != cam2d.x))

        emitter = ParticleEmitter(
            x=80,
            y=60,
            mode="2d",
            max_particles=12,
            speed=(1.0, 2.0),
            lifetime=(0.2, 0.3),
            size_start=4.0,
            size_end=1.0,
            color_start=(255, 255, 0),
            color_end=(255, 0, 0),
        )
        # Emit more than pool size -> pool caps at max_particles (no unbounded allocation!)
        emitter.emit(20)
        assert emitter.active_count == 12
        emitter_counts.append(emitter.active_count)

        actor = Actor()
        # Frame 1: palette swap red -> blue at (40, 40)
        rt.step_once()
        assert rt.renderer.canvas is not None
        assert rt.renderer.canvas.get_at((40, 40))[:3] == (20, 40, 240)

        # Frame 2: white flash overrides color
        rt.step_once()
        assert rt.renderer.canvas.get_at((40, 40))[:3] == (255, 255, 255)

        # Frames 3..6: tween finishes at x=120.0
        for _ in range(4):
            rt.step_once()
        assert math.isclose(actor.x, 120.0, abs_tol=1e-4)

        # Frame 7 triggers hit_stop(2) + camera_shake
        rt.step_once()
        assert tween_samples and math.isclose(tween_samples[0], 120.0, abs_tol=1e-4)
        ticks_before_hitstop = len(ticks)
        # Next 2 frames: logic is frozen by hit-stop while shake still updates!
        rt.step_once()
        rt.step_once()
        assert len(ticks) == ticks_before_hitstop
        assert cam3d._shake.remaining_frames < 5
        # Frame after hit-stop resumes logic
        rt.step_once()
        assert len(ticks) == ticks_before_hitstop + 1

        # Verify all 8 easing functions run cleanly at boundaries
        for name, fn in EASING_FUNCTIONS.items():
            assert math.isclose(fn(0.0), 0.0, abs_tol=1e-4), name
            assert math.isclose(fn(1.0), 1.0, abs_tol=1e-4), name
        assert any(cam_shake_observed)
        assert emitter_counts == [12]
        assert len(POST_EFFECT_SHADERS) == 6
    finally:
        divyr.runtime._active_runtime = prev_rt
        divyr.set_active_scheduler(prev_sched)


def test_physics_2d_pymunk_sync_and_cleanup():
    positions_y: list[float] = []
    body_counts: list[int] = []

    class Floor2D(Process):
        def __init__(self) -> None:
            super().__init__(x=160.0, y=200.0)

        def main(self):
            self.enable_physics(body_type="static", shape="box", size=(320.0, 20.0))
            while True:
                yield frame()

    class Crate2D(Process):
        def __init__(self) -> None:
            super().__init__(x=160.0, y=50.0)

        def main(self):
            self.enable_physics(body_type="dynamic", shape="box", mass=1.0, size=(20.0, 20.0))
            self.apply_impulse(40.0, 0.0)
            for _ in range(15):
                positions_y.append(self.y)
                yield frame()

    def setup():
        set_physics_gravity_2d(0.0, 600.0)
        Floor2D()
        Crate2D()

    rt = divyr.run(setup, width=320, height=240, headless=True, max_frames=20)
    # Crate fell downward (+Y) under gravity and then exited -> auto-removed from pymunk space!
    assert len(positions_y) == 15
    assert positions_y[-1] > positions_y[0] + 10.0
    # Only static Floor2D remains after Crate2D finished on frame 15
    body_counts.append(rt.physics_2d.body_count)
    assert body_counts == [1]
    assert rt.physics_ms >= 0.0


def test_physics_3d_rapier_sync_and_cleanup():
    positions_y: list[float] = []
    positions_x: list[float] = []

    class Ground3D(Process3D):
        def __init__(self) -> None:
            super().__init__(x=0.0, y=-0.5, z=0.0)

        def main(self):
            self.enable_physics_3d(body_type="static", shape="box", size=(40.0, 1.0, 40.0))
            while True:
                yield frame()

    class Ball3D(Process3D):
        def __init__(self) -> None:
            super().__init__(x=0.0, y=5.0, z=0.0)

        def main(self):
            self.enable_physics_3d(
                body_type="dynamic",
                shape="sphere",
                mass=1.0,
                radius=0.5,
                restitution=0.2,
            )
            self.set_velocity_3d(3.0, 0.0, 0.0)
            for _ in range(25):
                positions_y.append(self.y)
                positions_x.append(self.x)
                yield frame()
            # Self-terminates -> must auto-remove from rapier3d PhysicsWorld

    def setup():
        set_physics_gravity_3d(0.0, -9.81, 0.0)
        Ground3D()
        Ball3D()

    rt = divyr.run(setup, width=320, height=180, headless=True, mode="3d", max_frames=30)
    assert len(positions_y) == 25
    assert positions_y[-1] < positions_y[0] - 0.5
    assert positions_x[-1] > positions_x[0] + 0.5
    # Ball3D finished at frame 25 -> auto-removed, only static Ground3D remains
    assert rt.physics_3d.body_count == 1
    assert rt.physics_ms >= 0.0
