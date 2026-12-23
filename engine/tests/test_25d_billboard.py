"""Tests for 2.5D mode (3D level + 2D FPG upright/billboard sprites + blob shadows + HUD overlay)."""

from __future__ import annotations

import math

import divyr
from divyr import (
    AABB,
    BoxCollider,
    Camera3D,
    FLAG_FLIP_H,
    Process3D,
    Surface,
    add_static_collider,
    create_cube_model,
    create_fpg,
    frame,
    set_camera_3d,
    write,
)


def test_25d_upright_sprite_billboard_and_blob_shadow():
    fpg = create_fpg("hero_25d")
    hero_tex = Surface((16, 24), (255, 80, 80, 255))
    coin_tex = Surface((12, 12), (255, 220, 40, 255))
    fpg.add_surface(1, hero_tex, alias="hero")
    fpg.add_surface(2, coin_tex, alias="coin")

    observed_ground: list[float | None] = []
    collected: list[int] = []

    class Coin25D(Process3D):
        def __init__(self, x: float, y: float) -> None:
            super().__init__(
                x=x,
                y=y,
                z=0.0,
                fpg=fpg,
                graph="coin",
                sprite_mode="billboard",
                pixels_per_unit=16.0,
                collider=BoxCollider(size=(0.8, 0.8, 0.8)),
            )

        def main(self):
            while True:
                yield frame()

    class Hero25D(Process3D):
        def __init__(self) -> None:
            super().__init__(
                x=0.0,
                y=2.5,
                z=0.0,
                fpg=fpg,
                graph="hero",
                sprite_mode="quad_upright",
                pixels_per_unit=16.0,
                blob_shadow=True,
                blob_shadow_radius=0.5,
                flags=FLAG_FLIP_H,
                collider=BoxCollider(size=(0.8, 1.4, 0.8)),
            )

        def main(self):
            for _ in range(5):
                gy = self.ground_y(max_distance=10.0)
                observed_ground.append(gy)
                self.x += 0.5
                hit = self.collision_3d(Coin25D)
                if hit is not None:
                    collected.append(hit.id)
                    divyr.signal(hit, divyr.S_KILL)
                yield frame()

    class LevelBlock(Process3D):
        def __init__(self) -> None:
            super().__init__(
                x=0.0,
                y=-0.5,
                z=0.0,
                model=create_cube_model(20.0, 1.0, 4.0, name="platform_block"),
                color=(80, 120, 180),
            )

        def main(self):
            while True:
                yield frame()

    hero_ref: list[Hero25D] = []

    def setup():
        # Static floor AABB top surface at y=0.0
        add_static_collider(AABB(divyr.Vec3(-10.0, -1.0, -2.0), divyr.Vec3(10.0, 0.0, 2.0)), name="floor")
        LevelBlock()
        hero = Hero25D()
        hero_ref.append(hero)
        Coin25D(x=1.5, y=2.5)
        cam = Camera3D(position=(0.0, 3.0, 9.0), target=(0.0, 1.5, 0.0), fov=45.0)
        cam.follow(hero, offset=(0.0, 1.5, 9.0), look_offset=(0.0, 0.5, 0.0), smoothing=1.0, lock_z=9.0)
        set_camera_3d(cam)
        write(8, 8, "2.5D HUD", color=(255, 255, 255), size=14)

    rt = divyr.run(setup, width=320, height=180, headless=True, mode="2.5d", max_frames=5)

    assert rt.mode == "2.5d"
    assert len(collected) == 1
    assert all(gy is not None and math.isclose(gy, 0.0, abs_tol=1e-4) for gy in observed_ground)

    # Verify IPC summary classifies 2.5D sprite correctly
    hero = hero_ref[0]
    summary = hero.to_summary_dict()
    assert summary["space"] == "billboard"
    assert summary["billboard"] == "quad_upright"
    assert summary["flags"] == FLAG_FLIP_H
    assert summary["visible"] is True

    # Camera followed hero along X while locking Z=9.0
    assert rt.scene_3d.active_camera is not None
    assert math.isclose(rt.scene_3d.active_camera.position.z, 9.0, abs_tol=1e-5)
    assert rt.scene_3d.active_camera.position.x > 1.0

    # Verify HUD text was drawn onto the logical canvas and 3D draw calls counted (level + hero + blob shadow)
    assert rt.renderer.last_draw_calls >= 3
    assert rt.renderer.canvas is not None
    assert any(
        rt.renderer.canvas.get_at((x, y))[:3] != (15, 17, 26)
        for x in range(8, 90)
        for y in range(8, 26)
    )
