"""Obsidian Crypt 3D — Full 3D Arena / Dungeon Demo for Divyr v0.6.0.

Demonstrates:
- 3D arena and character models loaded from binary `.glb` assets
- Automatic static colliders & entity spawning via `spawn_from_glb(...)`
- `Process3D` player knight with camera-relative movement, dash pulse, and wall sliding
- Orbital / third-person `Camera3D` (`Q`/`E` camera yaw rotation)
- Multi-light 3D scene (`Light3D` ambient + directional + glowing pillar point lights)
- Atmospheric `FogConfig`, `Skybox`, `CollisionSystem3D` (`CapsuleCollider`/`SphereCollider`/`raycast`)
- Reactive `.dui` / `.dcss` HUD overlay with health bar
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from pathlib import Path

from divyr import (
    Camera3D,
    CapsuleCollider,
    FogConfig,
    GlbMarker,
    Light3D,
    Model,
    ParticleEmitter,
    Process,
    Process3D,
    S_KILL,
    S_KILL_TREE,
    Skybox,
    SphereCollider,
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
MODELS_DIR = ASSETS_DIR / "models"
SFX_DIR = ASSETS_DIR / "sfx"
DUNGEON_GLB = MODELS_DIR / "dungeon.glb"


@dataclass
class CryptState:
    score: int = 0
    relics: int = 0
    total_relics: int = 0
    hp: int = 100
    max_hp: int = 100
    victory: bool = False
    game_over: bool = False
    banner: str = ""
    arena_model: Model | None = None
    hero_model: Model | None = None
    enemy_model: Model | None = None
    relic_model: Model | None = None
    particles: ParticleEmitter | None = None
    sfx: dict[str, object] | None = None

    def __post_init__(self) -> None:
        if self.sfx is None:
            self.sfx = {}


STATE = CryptState()


def play_sfx(name: str, pos: Vec3 | None = None, volume: float = 0.6) -> None:
    if STATE.sfx is None:
        return
    snd = STATE.sfx.get(name)
    if snd is not None:
        play_sound(snd, volume=volume, position_3d=pos, max_distance=30.0)


class CryptArena(Process3D):
    """Static 3D obsidian dungeon arena mesh."""

    def __init__(self) -> None:
        super().__init__(x=0.0, y=0.0, z=0.0, model=STATE.arena_model, cast_shadow=False)

    def main(self):
        while True:
            yield frame()


class RelicPickup(Process3D):
    """Spinning golden 3D relic crystal."""

    def __init__(self, marker: GlbMarker) -> None:
        super().__init__(
            x=marker.x,
            y=marker.y,
            z=marker.z,
            model=STATE.relic_model,
            blob_shadow=True,
            blob_shadow_radius=0.4,
            collider=SphereCollider(radius=0.65, is_trigger=True),
        )
        self.base_y = marker.y

    def main(self):
        t = 0
        while True:
            self.ry = (self.ry + 2.4) % 360.0
            self.y = self.base_y + math.sin(t * 0.08) * 0.18
            t += 1
            yield frame()


class SentinelEnemy(Process3D):
    """Hovering crimson crystal sentinel patrolling its crypt sector."""

    def __init__(self, marker: GlbMarker) -> None:
        super().__init__(
            x=marker.x,
            y=marker.y,
            z=marker.z,
            model=STATE.enemy_model,
            blob_shadow=True,
            blob_shadow_radius=0.55,
            collider=SphereCollider(radius=0.72),
        )
        self.home_x = marker.x
        self.home_z = marker.z
        self.base_y = marker.y
        self.patrol_radius = float(marker.extras.get("patrol_radius", 3.0))
        self.phase = (marker.x * 0.7 + marker.z * 0.4)

    def main(self):
        t = 0
        while True:
            ang = t * 0.032 + self.phase
            self.x = self.home_x + math.cos(ang) * self.patrol_radius
            self.z = self.home_z + math.sin(ang) * self.patrol_radius
            self.y = self.base_y + math.sin(t * 0.11) * 0.16
            self.ry = (self.ry - 3.2) % 360.0
            t += 1
            yield frame()


class HeroKnight(Process3D):
    """3D player knight with orbital TPS camera, wall sliding, and dash pulse."""

    MOVE_SPEED = 0.15
    DASH_SPEED = 0.34

    def __init__(self, marker: GlbMarker, camera: Camera3D) -> None:
        super().__init__(
            x=marker.x,
            y=marker.y,
            z=marker.z,
            model=STATE.hero_model,
            blob_shadow=True,
            blob_shadow_radius=0.48,
            collider=CapsuleCollider(radius=0.45, height=1.2),
            priority=10,
        )
        self.camera = camera
        self.orbit_yaw = 0.0
        self.dash_frames = 0
        self.dash_cooldown = 0
        self.invuln = 0

    def _try_move(self, dx: float, dz: float) -> None:
        # Slide independently on X and Z using static collider raycasts
        if abs(dx) > 1e-5:
            hit_x = raycast(
                Vec3(self.x, self.y, self.z),
                Vec3(1.0 if dx > 0 else -1.0, 0.0, 0.0),
                max_distance=0.58 + abs(dx),
                ignore=self,
            )
            if hit_x is None:
                self.x = max(-10.8, min(10.8, self.x + dx))

        if abs(dz) > 1e-5:
            hit_z = raycast(
                Vec3(self.x, self.y, self.z),
                Vec3(0.0, 0.0, 1.0 if dz > 0 else -1.0),
                max_distance=0.58 + abs(dz),
                ignore=self,
            )
            if hit_z is None:
                self.z = max(-10.8, min(10.8, self.z + dz))

    def main(self):
        while True:
            # Camera orbit control (Q / E)
            if key("q"):
                self.orbit_yaw -= 2.2
            if key("e"):
                self.orbit_yaw += 2.2

            if not STATE.victory and not STATE.game_over:
                # Camera-relative movement on XZ plane
                in_x = 0.0
                in_z = 0.0
                if key("a") or key("left"):
                    in_x -= 1.0
                if key("d") or key("right"):
                    in_x += 1.0
                if key("w") or key("up"):
                    in_z -= 1.0
                if key("s") or key("down"):
                    in_z += 1.0

                if self.dash_cooldown > 0:
                    self.dash_cooldown -= 1
                if key_pressed("space") and self.dash_cooldown <= 0:
                    self.dash_frames = 10
                    self.dash_cooldown = 36
                    self.flash(frames=6, color=(120, 225, 255))
                    camera_shake(intensity=0.16, duration_frames=6)
                    if STATE.particles is not None:
                        STATE.particles.emit(12, x=self.x, y=self.y, z=self.z)
                    play_sfx("dash", self.position, volume=0.55)

                speed = self.DASH_SPEED if self.dash_frames > 0 else self.MOVE_SPEED
                if self.dash_frames > 0:
                    self.dash_frames -= 1

                if in_x != 0.0 or in_z != 0.0:
                    norm = math.hypot(in_x, in_z)
                    in_x /= norm
                    in_z /= norm
                    rad = math.radians(self.orbit_yaw)
                    cos_y, sin_y = math.cos(rad), math.sin(rad)
                    world_dx = (in_x * cos_y + in_z * sin_y) * speed
                    world_dz = (-in_x * sin_y + in_z * cos_y) * speed
                    self._try_move(world_dx, world_dz)
                    self.ry = math.degrees(math.atan2(-world_dx, -world_dz))

                # Keep grounded on arena floor / dais
                gy = self.ground_y(max_distance=6.0)
                if gy is not None:
                    self.y = gy + 0.52

                # Collect relics
                relic = self.collision_3d(RelicPickup)
                if relic is not None:
                    play_sfx("pickup", relic.position, volume=0.62)
                    if STATE.particles is not None:
                        STATE.particles.emit(16, x=relic.x, y=relic.y, z=relic.z)
                    signal(relic, S_KILL)
                    STATE.relics += 1
                    STATE.score += 250
                    if STATE.relics >= STATE.total_relics and STATE.total_relics > 0:
                        STATE.victory = True
                        STATE.score += 1000
                        STATE.banner = "ALL RELICS RECOVERED! PRESS R TO PLAY AGAIN"
                        play_sfx("win", None, volume=0.75)

                # Enemy contact damage
                if self.invuln > 0:
                    self.invuln -= 1
                    self.visible = (self.invuln // 4) % 2 == 0
                else:
                    self.visible = True
                    enemy = self.collision_3d(SentinelEnemy)
                    if enemy is not None and self.dash_frames == 0:
                        STATE.hp = max(0, STATE.hp - 25)
                        self.flash(frames=8, color=(255, 95, 110))
                        camera_shake(intensity=0.42, duration_frames=14)
                        hit_stop(4)
                        if STATE.particles is not None:
                            STATE.particles.emit(14, x=self.x, y=self.y, z=self.z)
                        play_sfx("hurt", self.position, volume=0.68)
                        self.invuln = 50
                        if STATE.hp <= 0:
                            STATE.game_over = True
                            STATE.banner = "FALLEN IN THE CRYPT — PRESS R TO RETRY"

            # Smooth orbital third-person camera update
            self.camera.orbit(
                self.position,
                yaw_deg=self.orbit_yaw,
                pitch_deg=30.0,
                distance=10.5,
                look_offset=(0.0, 0.9, 0.0),
            )
            yield frame()


class CryptWorld(Process):
    """Owns the 3D crypt arena, lights, fog, camera, and all spawned entities."""

    def __init__(self) -> None:
        super().__init__(priority=20)

    def main(self):
        clear_static_colliders()
        clear_lights()
        clear_effects()
        add_effect("vignette", intensity=0.45)

        STATE.particles = ParticleEmitter(
            mode="3d",
            max_particles=160,
            speed=(1.8, 4.8),
            gravity=-4.0,
            lifetime=(0.25, 0.6),
            size_start=0.2,
            size_end=0.05,
            color_start=(255, 200, 90),
            color_end=(140, 80, 255),
        )

        set_skybox(Skybox(top_color=(10, 12, 24), bottom_color=(24, 28, 48)))
        add_light(Light3D(kind="ambient", color=(48, 52, 78), intensity=0.55, name="crypt_ambient"))
        add_light(
            Light3D(
                kind="directional",
                direction=(-0.3, -1.0, -0.4),
                color=(175, 195, 255),
                intensity=0.8,
                name="moonlight",
                cast_shadows=True,
            )
        )
        set_fog(FogConfig(enabled=True, color=(14, 16, 26), density=0.022, start=10.0, end=42.0))

        cam = Camera3D(position=(0.0, 6.5, 16.0), target=(0.0, 0.9, 8.0), fov=60.0)
        set_camera_3d(cam)

        CryptArena()

        relic_count = 0

        def spawn_relic(m: GlbMarker) -> RelicPickup:
            nonlocal relic_count
            relic_count += 1
            return RelicPickup(m)

        def spawn_brazier_light(m: GlbMarker) -> None:
            add_light(
                Light3D(
                    kind="point",
                    position=m.position,
                    color=(255, 170, 75),
                    intensity=1.2,
                    range=14.0,
                    name=m.name,
                )
            )

        spawn_from_glb(
            DUNGEON_GLB,
            mapping={
                "spawn_player": lambda m: HeroKnight(m, cam),
                "spawn_coin_": spawn_relic,
                "spawn_enemy_": SentinelEnemy,
                "spawn_light_": spawn_brazier_light,
            },
            create_colliders=True,
        )
        STATE.total_relics = relic_count

        while True:
            yield frame()


class Hud3D(UIProcess):
    """Declarative `.dui` HUD overlaid cleanly on top of the 3D crypt."""

    def main(self):
        self.load_ui("assets/ui/hud.dui", z=-500, coordinate_space="logical")
        self.ui.bind(STATE)
        banner_box = self.ui.query("#banner-box")
        hp_bar = self.ui.query("#hp-bar")

        while True:
            if banner_box is not None:
                banner_box.toggle_class("hidden", not bool(STATE.banner))
            if hp_bar is not None:
                hp_bar.toggle_class("low", STATE.hp <= 30)
            yield frame()


class CryptDirector(Process):
    """Top-level director loading 3D `.glb` assets and managing restart/quit."""

    def __init__(self) -> None:
        super().__init__(priority=100)
        self.world: CryptWorld | None = None

    def _start_run(self) -> None:
        if self.world is not None:
            signal(self.world, S_KILL_TREE)
        STATE.score = 0
        STATE.relics = 0
        STATE.hp = STATE.max_hp
        STATE.victory = False
        STATE.game_over = False
        STATE.banner = ""
        self.world = CryptWorld()

    def main(self):
        set_clear_color(14, 16, 26)
        STATE.arena_model = load_model(DUNGEON_GLB)
        STATE.hero_model = load_model(MODELS_DIR / "hero_knight.glb")
        STATE.enemy_model = load_model(MODELS_DIR / "enemy_sentinel.glb")
        STATE.relic_model = load_model(MODELS_DIR / "relic_gem.glb")
        for sfx_name in ("pickup", "dash", "hurt", "win"):
            assert STATE.sfx is not None
            STATE.sfx[sfx_name] = load_sound(SFX_DIR / f"{sfx_name}.wav")

        Hud3D()
        self._start_run()

        while True:
            if key_pressed("escape"):
                exit_game()
                return
            if key_pressed("r"):
                self._start_run()
            yield frame()


if __name__ == "__main__":
    run(
        CryptDirector,
        width=640,
        height=360,
        fps=60,
        scale=2,
        title="Obsidian Crypt 3D — Divyr 3D Arena Demo",
        mode="3d",
    )
