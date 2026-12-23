"""Skybridge 2.5D — 2.5D Platformer Demo (3D .glb level + 2D .dfpg sprites).

Demonstrates Divyr v0.6.0's hybrid 2.5D architecture on Raylib:
- 3D level geometry loaded from `assets/models/level1.glb`
- Automatic static colliders & entity spawning via `spawn_from_glb(...)`
- 2D `.dfpg` pixel-art sprites rendered in 3D space (`sprite_mode="quad_upright"`)
  with alpha-cutout depth testing and projected `blob_shadow`
- Smooth side-following `Camera3D` with real 3D perspective parallax
- 3D collisions (`BoxCollider`, `collision_3d`, `raycast`, `ground_y`)
- Lighting (`Light3D`), atmospheric `FogConfig`, `Skybox`, and `.dui`/`.dcss` HUD
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from pathlib import Path

from divyr import (
    BoxCollider,
    Camera3D,
    FLAG_FLIP_H,
    FLAG_NONE,
    FogConfig,
    Fpg,
    GlbMarker,
    Light3D,
    Model,
    ParticleEmitter,
    Process,
    Process3D,
    S_KILL,
    S_KILL_TREE,
    Skybox,
    UIProcess,
    Vec3,
    add_effect,
    add_light,
    camera_shake,
    clear_effects,
    clear_lights,
    clear_static_colliders,
    exit_game,
    frame,
    hit_stop,
    key,
    key_pressed,
    load_fpg,
    load_model,
    load_sound,
    play_sound,
    raycast,
    run,
    set_camera_3d,
    set_clear_color,
    set_fog,
    set_skybox,
    signal,
    spawn_from_glb,
)

ASSETS_DIR = Path(__file__).resolve().parent / "assets"
SFX_DIR = ASSETS_DIR / "sfx"
LEVEL_GLB = ASSETS_DIR / "models" / "level1.glb"


@dataclass
class GameState:
    score: int = 0
    coins: int = 0
    total_coins: int = 0
    lives: int = 3
    victory: bool = False
    game_over: bool = False
    banner: str = ""
    fpg: Fpg | None = None
    level_model: Model | None = None
    particles: ParticleEmitter | None = None
    sfx: dict[str, object] | None = None

    def __post_init__(self) -> None:
        if self.sfx is None:
            self.sfx = {}


STATE = GameState()


def play_sfx(name: str, pos: Vec3 | None = None, volume: float = 0.6) -> None:
    if STATE.sfx is None:
        return
    snd = STATE.sfx.get(name)
    if snd is not None:
        play_sound(snd, volume=volume, position_3d=pos, max_distance=28.0)


class LevelGeometry(Process3D):
    """Static 3D skybridge mesh loaded from `level1.glb`."""

    def __init__(self) -> None:
        super().__init__(x=0.0, y=0.0, z=0.0, model=STATE.level_model, cast_shadow=False)

    def main(self):
        while True:
            yield frame()


class Sparkle25D(Process3D):
    """Short-lived 2D billboard sparkle particle in 3D space."""

    def __init__(self, x: float, y: float, z: float, vx: float, vy: float) -> None:
        super().__init__(
            x=x,
            y=y,
            z=z,
            fpg=STATE.fpg,
            graph="sparkle",
            sprite_mode="billboard",
            pixels_per_unit=16.0,
            scale=0.85,
        )
        self.vx = vx
        self.vy = vy

    def main(self):
        for step in range(18):
            self.x += self.vx
            self.y += self.vy
            self.vy -= 0.008
            self.alpha = max(0, 255 - step * 14)
            yield frame()


def spawn_burst(x: float, y: float, z: float = 0.0, count: int = 6) -> None:
    if STATE.particles is not None:
        STATE.particles.emit(count * 2, x=x, y=y, z=z)
    for i in range(count):
        ang = (math.tau * i) / count
        Sparkle25D(x, y, z, math.cos(ang) * 0.09, math.sin(ang) * 0.09 + 0.06)


class Coin25D(Process3D):
    """Floating collectible 2D sprite coin in the 3D world."""

    def __init__(self, marker: GlbMarker) -> None:
        super().__init__(
            x=marker.x,
            y=marker.y,
            z=marker.z,
            fpg=STATE.fpg,
            graph="coin_1",
            sprite_mode="quad_upright",
            pixels_per_unit=16.0,
            blob_shadow=True,
            blob_shadow_radius=0.28,
            collider=BoxCollider(size=(0.65, 0.65, 0.65), is_trigger=True),
        )
        self.base_y = marker.y

    def main(self):
        t = 0
        while True:
            self.graph = "coin_1" if (t // 10) % 2 == 0 else "coin_2"
            self.y = self.base_y + math.sin(t * 0.1) * 0.16
            t += 1
            yield frame()


class Slime25D(Process3D):
    """Patrolling 2D sprite slime walking along 3D skybridge platforms."""

    def __init__(self, marker: GlbMarker) -> None:
        super().__init__(
            x=marker.x,
            y=marker.y,
            z=marker.z,
            fpg=STATE.fpg,
            graph="slime_1",
            sprite_mode="quad_upright",
            pixels_per_unit=16.0,
            blob_shadow=True,
            blob_shadow_radius=0.38,
            collider=BoxCollider(size=(0.75, 0.65, 0.75)),
        )
        self.vx = -0.045
        self.home_x = marker.x

    def main(self):
        t = 0
        while True:
            self.graph = "slime_1" if (t // 14) % 2 == 0 else "slime_2"
            self.flags = FLAG_FLIP_H if self.vx > 0 else FLAG_NONE

            # Keep grounded on the 3D platform below
            gy = self.ground_y(max_distance=4.0)
            if gy is not None:
                self.y = gy + 0.35

            # Look ahead with a downward raycast to avoid walking off platform edges
            ahead_x = self.x + (0.55 if self.vx > 0 else -0.55)
            floor_ahead = raycast(Vec3(ahead_x, self.y + 0.3, self.z), Vec3(0.0, -1.0, 0.0), max_distance=1.2, ignore=self)
            wall_ahead = raycast(
                Vec3(self.x, self.y + 0.15, self.z),
                Vec3(1.0 if self.vx > 0 else -1.0, 0.0, 0.0),
                max_distance=0.5,
                ignore=self,
            )
            if floor_ahead is None or wall_ahead is not None or abs(self.x - self.home_x) > 2.4:
                self.vx = -self.vx
            else:
                self.x += self.vx

            t += 1
            yield frame()


class GoalFlag25D(Process3D):
    """Waving 2D goal flag perched on the 3D golden pedestal."""

    def __init__(self, marker: GlbMarker) -> None:
        super().__init__(
            x=marker.x,
            y=marker.y,
            z=marker.z,
            fpg=STATE.fpg,
            graph="flag_1",
            sprite_mode="quad_upright",
            pixels_per_unit=14.0,
            collider=BoxCollider(size=(1.0, 1.8, 1.0), is_trigger=True),
        )

    def main(self):
        t = 0
        while True:
            self.graph = "flag_1" if (t // 12) % 2 == 0 else "flag_2"
            t += 1
            yield frame()


class Hero25D(Process3D):
    """Playable 2.5D hero sprite navigating a 3D `.glb` world with raycast ground/wall checks."""

    GRAVITY = 0.018
    MAX_FALL = -0.34
    MOVE_SPEED = 0.135
    JUMP_SPEED = 0.31
    HALF_HEIGHT = 0.55

    def __init__(self, marker: GlbMarker) -> None:
        super().__init__(
            x=marker.x,
            y=marker.y,
            z=marker.z,
            fpg=STATE.fpg,
            graph="hero_idle",
            sprite_mode="quad_upright",
            pixels_per_unit=14.0,
            blob_shadow=True,
            blob_shadow_radius=0.42,
            collider=BoxCollider(size=(0.75, 1.1, 0.75)),
            priority=10,
        )
        self.spawn_pos = (marker.x, marker.y, marker.z)
        self.vx = 0.0
        self.vy = 0.0
        self.on_ground = False
        self.coyote_frames = 0
        self.jump_buffer = 0
        self.invuln = 0

    def _respawn_or_die(self) -> bool:
        play_sfx("hurt", self.position, volume=0.65)
        STATE.lives -= 1
        self.flash(frames=8, color=(255, 90, 90))
        camera_shake(intensity=0.35, duration_frames=12)
        hit_stop(3)
        spawn_burst(self.x, self.y, self.z, count=8)
        if STATE.lives <= 0:
            STATE.game_over = True
            STATE.banner = "GAME OVER — PRESS R TO RETRY"
            return True
        self.x, self.y, self.z = self.spawn_pos
        self.vx = 0.0
        self.vy = 0.0
        self.invuln = 60
        return False

    def main(self):
        anim_tick = 0
        while True:
            if STATE.victory or STATE.game_over:
                self.graph = "hero_idle"
                yield frame()
                continue

            # 1. Horizontal input
            move = 0.0
            if key("left") or key("a"):
                move -= 1.0
                self.flags = FLAG_FLIP_H
            if key("right") or key("d"):
                move += 1.0
                self.flags = FLAG_NONE
            self.vx = move * self.MOVE_SPEED

            # Horizontal wall raycast against static 3D colliders
            if abs(self.vx) > 1e-4:
                step_dir = Vec3(1.0 if self.vx > 0 else -1.0, 0.0, 0.0)
                wall_hit = raycast(
                    Vec3(self.x, self.y, self.z),
                    step_dir,
                    max_distance=0.45 + abs(self.vx),
                    ignore=self,
                )
                if wall_hit is None:
                    self.x += self.vx

            # 2. Coyote time & jump buffer
            if self.on_ground:
                self.coyote_frames = 6
            elif self.coyote_frames > 0:
                self.coyote_frames -= 1

            if key_pressed("space") or key_pressed("w") or key_pressed("up"):
                self.jump_buffer = 6
            elif self.jump_buffer > 0:
                self.jump_buffer -= 1

            if self.jump_buffer > 0 and self.coyote_frames > 0:
                self.vy = self.JUMP_SPEED
                self.on_ground = False
                self.coyote_frames = 0
                self.jump_buffer = 0
                play_sfx("jump", self.position, volume=0.52)

            # 3. Vertical gravity + floor/ceiling raycast
            self.vy = max(self.MAX_FALL, self.vy - self.GRAVITY)
            next_y = self.y + self.vy
            self.on_ground = False

            if self.vy <= 0.0:
                floor_hit = raycast(
                    Vec3(self.x, self.y + 0.1, self.z),
                    Vec3(0.0, -1.0, 0.0),
                    max_distance=self.HALF_HEIGHT + abs(self.vy) + 0.18,
                    ignore=self,
                )
                if floor_hit is not None and floor_hit.point.y >= next_y - self.HALF_HEIGHT - 0.05:
                    self.y = floor_hit.point.y + self.HALF_HEIGHT
                    self.vy = 0.0
                    self.on_ground = True
                else:
                    self.y = next_y
            else:
                ceil_hit = raycast(
                    Vec3(self.x, self.y, self.z),
                    Vec3(0.0, 1.0, 0.0),
                    max_distance=self.HALF_HEIGHT + self.vy + 0.05,
                    ignore=self,
                )
                if ceil_hit is not None:
                    self.y = ceil_hit.point.y - self.HALF_HEIGHT
                    self.vy = 0.0
                else:
                    self.y = next_y

            # Pit fall check
            if self.y < -6.0:
                if self._respawn_or_die():
                    continue

            # 4. Sprite animation
            if not self.on_ground:
                self.graph = "hero_jump"
            elif abs(self.vx) > 0.01:
                anim_tick += 1
                self.graph = "hero_run1" if (anim_tick // 8) % 2 == 0 else "hero_run2"
            else:
                self.graph = "hero_idle"

            # 5. Collect coins
            coin = self.collision_3d(Coin25D)
            if coin is not None:
                play_sfx("coin", coin.position, volume=0.55)
                spawn_burst(coin.x, coin.y, coin.z, count=6)
                signal(coin, S_KILL)
                STATE.coins += 1
                STATE.score += 100

            # 6. Enemy stomp vs side hit
            if self.invuln > 0:
                self.invuln -= 1
                self.alpha = 115 if (self.invuln // 4) % 2 == 0 else 255
            else:
                self.alpha = 255
                slime = self.collision_3d(Slime25D)
                if slime is not None:
                    if self.vy < -0.02 and self.y > slime.y + 0.15:
                        play_sfx("stomp", slime.position, volume=0.65)
                        camera_shake(intensity=0.22, duration_frames=8)
                        hit_stop(3)
                        spawn_burst(slime.x, slime.y, slime.z, count=8)
                        signal(slime, S_KILL)
                        STATE.score += 250
                        self.vy = 0.24
                    else:
                        if self._respawn_or_die():
                            continue

            # 7. Goal flag check
            flag = self.collision_3d(GoalFlag25D)
            if flag is not None and not STATE.victory:
                STATE.victory = True
                STATE.score += 1000
                STATE.banner = "SKYBRIDGE CLEAR! PRESS R TO PLAY AGAIN"
                play_sfx("win", None, volume=0.72)
                spawn_burst(flag.x, flag.y + 0.5, flag.z, count=12)

            yield frame()


class World25D(Process):
    """Owns the 3D level geometry, markers, camera, and all spawned 2.5D entities."""

    def __init__(self) -> None:
        super().__init__(priority=20)

    def main(self):
        clear_static_colliders()
        clear_lights()
        clear_effects()
        add_effect("vignette", intensity=0.32)

        STATE.particles = ParticleEmitter(
            mode="3d",
            max_particles=128,
            speed=(1.5, 4.2),
            gravity=-5.0,
            lifetime=(0.28, 0.65),
            size_start=0.18,
            size_end=0.04,
            color_start=(255, 232, 110),
            color_end=(255, 120, 40),
        )

        # Lighting, skybox & subtle distance fog
        set_skybox(Skybox(top_color=(26, 46, 92), bottom_color=(120, 178, 232)))
        add_light(Light3D(kind="ambient", color=(90, 108, 145), intensity=0.55, name="sky_ambient"))
        add_light(
            Light3D(
                kind="directional",
                direction=(-0.35, -1.0, -0.4),
                color=(255, 246, 224),
                intensity=1.0,
                name="sun",
                cast_shadows=True,
            )
        )
        set_fog(FogConfig(enabled=True, color=(92, 138, 196), start=22.0, end=85.0))

        # Static 3D skybridge level
        LevelGeometry()

        hero_ref: list[Hero25D] = []
        coin_count = 0

        def spawn_hero(m: GlbMarker) -> Hero25D:
            h = Hero25D(m)
            hero_ref.append(h)
            return h

        def spawn_coin(m: GlbMarker) -> Coin25D:
            nonlocal coin_count
            coin_count += 1
            return Coin25D(m)

        spawn_from_glb(
            LEVEL_GLB,
            mapping={
                "spawn_player": spawn_hero,
                "spawn_coin_": spawn_coin,
                "spawn_enemy_": Slime25D,
                "spawn_goal": GoalFlag25D,
            },
            create_colliders=True,
        )
        STATE.total_coins = coin_count

        # Side-scrolling 3D perspective camera smoothly tracking the 2.5D hero
        cam = Camera3D(position=(0.0, 3.6, 11.0), target=(1.0, 1.0, 0.0), fov=52.0)
        if hero_ref:
            cam.follow(
                hero_ref[0],
                offset=(1.2, 2.8, 11.0),
                look_offset=(1.6, 0.6, 0.0),
                smoothing=0.12,
                lock_z=11.0,
            )
        set_camera_3d(cam)

        while True:
            yield frame()


class Hud25D(UIProcess):
    """Declarative `.dui` HUD overlaid cleanly on top of the 3D scene."""

    def main(self):
        self.load_ui("assets/ui/hud.dui", z=-500, coordinate_space="logical")
        self.ui.bind(STATE)
        banner_box = self.ui.query("#banner-box")

        while True:
            if banner_box is not None:
                banner_box.toggle_class("hidden", not bool(STATE.banner))
            yield frame()


class Director25D(Process):
    """Top-level director handling asset loading, restart, and quit."""

    def __init__(self) -> None:
        super().__init__(priority=100)
        self.world: World25D | None = None

    def _start_level(self) -> None:
        if self.world is not None:
            signal(self.world, S_KILL_TREE)
        STATE.score = 0
        STATE.coins = 0
        STATE.lives = 3
        STATE.victory = False
        STATE.game_over = False
        STATE.banner = ""
        self.world = World25D()

    def main(self):
        set_clear_color(48, 86, 146)
        STATE.fpg = load_fpg(ASSETS_DIR / "sprites.dfpg")
        STATE.level_model = load_model(LEVEL_GLB)
        for sfx_name in ("jump", "coin", "stomp", "hurt", "win"):
            assert STATE.sfx is not None
            STATE.sfx[sfx_name] = load_sound(SFX_DIR / f"{sfx_name}.wav")

        Hud25D()
        self._start_level()

        while True:
            if key_pressed("escape"):
                exit_game()
                return
            if key_pressed("r"):
                self._start_level()
            yield frame()


if __name__ == "__main__":
    run(
        Director25D,
        width=640,
        height=360,
        fps=60,
        scale=2,
        title="Skybridge 2.5D — Divyr 2.5D Platformer Demo",
        mode="2.5d",
    )
