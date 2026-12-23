"""Star Vanguard — Vertical Shoot'em Up example for Divyr.

Demonstrates classic DIV-style architecture:
- 50+ simultaneous autonomous Processes (parallax starfield, waves of enemies,
  player ship, rapid-fire lasers, enemy bullets, multi-frame explosions, powerups)
- `yield frame()` & `yield frame(200)` cadence control
- Control points via `get_point(1/2/3)` for gun barrels
- Pixel-perfect `collision()` with spatial hashing
- Process hierarchy & tree signals (`S_FREEZE_TREE`, `S_WAKEUP_TREE`, `S_KILL_TREE`)
- Dynamic HUD via `write()`
"""

from __future__ import annotations

import math
import random
from pathlib import Path

from divyr import (
    Fpg,
    Process,
    S_FREEZE_TREE,
    S_KILL,
    S_KILL_TREE,
    S_WAKEUP_TREE,
    delete_text,
    exit_game,
    frame,
    get_active_scheduler,
    key,
    key_pressed,
    load_fpg,
    load_sound,
    play_sound,
    run,
    set_clear_color,
    signal,
    write,
)

WIDTH = 320
HEIGHT = 240

ASSETS_DIR = Path(__file__).resolve().parent / "assets"
SFX_DIR = ASSETS_DIR / "sfx"


def pan_from_x(x: float) -> float:
    """Map logical screen X (0..WIDTH) to gentle stereo pan (-0.85..+0.85)."""
    return max(-0.85, min(0.85, (x / WIDTH) * 2.0 - 1.0))


class GameState:
    """Shared mutable state for the current run."""

    def __init__(self) -> None:
        self.score: int = 0
        self.lives: int = 3
        self.wave: int = 1
        self.paused: bool = False
        self.game_over: bool = False
        self.fpg: Fpg | None = None
        self.player: PlayerShip | None = None
        self.sfx: dict[str, object] = {}


STATE = GameState()


def play_sfx(name: str, x: float = WIDTH / 2.0, volume: float = 0.6) -> None:
    snd = STATE.sfx.get(name)
    if snd is not None:
        play_sound(snd, volume=volume, pan=pan_from_x(x))


class Star(Process):
    """Parallax background star."""

    def __init__(self, layer: int = 0) -> None:
        self.fpg = STATE.fpg
        self.layer = layer
        self.x = random.uniform(2, WIDTH - 2)
        self.y = random.uniform(0, HEIGHT)
        if layer == 0:
            self.graph = "star_small"
            self.z = 100
            self.speed = random.uniform(0.5, 1.0)
            self.alpha = random.randint(90, 160)
        else:
            self.graph = "star_bright"
            self.z = 90
            self.speed = random.uniform(1.6, 2.8)
            self.alpha = random.randint(180, 255)

    def main(self):
        while True:
            self.y += self.speed
            if self.y > HEIGHT + 4:
                self.y = -4.0
                self.x = random.uniform(2, WIDTH - 2)
            yield frame()


class Explosion(Process):
    """4-frame pixel-art explosion animation."""

    def __init__(self, x: float, y: float, scale: float = 100.0) -> None:
        self.fpg = STATE.fpg
        self.x = x
        self.y = y
        self.z = -20
        self.size = scale
        self.angle = random.choice([0, 90, 180, 270])

    def main(self):
        for alias in ("exp1", "exp2", "exp3", "exp4"):
            self.graph = alias
            yield frame(200)  # hold each explosion frame for 2 logical frames
            yield frame(200)


class PowerUp(Process):
    """Drifting weapon upgrade orb."""

    def __init__(self, x: float, y: float) -> None:
        self.fpg = STATE.fpg
        self.graph = "powerup"
        self.x = x
        self.y = y
        self.z = -5

    def main(self):
        t = 0
        while self.y < HEIGHT + 16:
            self.y += 1.0
            self.x += math.sin(t * 0.12) * 0.6
            self.size = 100.0 + math.sin(t * 0.2) * 10.0
            t += 1
            yield frame()


class PlayerLaser(Process):
    """High-speed plasma bolt fired from player gun barrels."""

    def __init__(self, x: float, y: float, vx: float = 0.0, vy: float = -6.5) -> None:
        self.fpg = STATE.fpg
        self.graph = "laser"
        self.x = x
        self.y = y
        self.z = -10
        self.vx = vx
        self.vy = vy
        self.priority = 5

    def main(self):
        while -16 <= self.y <= HEIGHT + 16 and -16 <= self.x <= WIDTH + 16:
            self.x += self.vx
            self.y += self.vy
            yield frame()


class EnemyBullet(Process):
    """Glowing energy orb fired by enemy ships."""

    def __init__(self, x: float, y: float, vx: float, vy: float) -> None:
        self.fpg = STATE.fpg
        self.graph = "enemy_bullet"
        self.x = x
        self.y = y
        self.z = -8
        self.vx = vx
        self.vy = vy

    def main(self):
        while -12 <= self.x <= WIDTH + 12 and -12 <= self.y <= HEIGHT + 12:
            self.x += self.vx
            self.y += self.vy
            self.angle = (self.angle + 8) % 360
            yield frame()


class Enemy(Process):
    """Base class for hostile ships."""

    hp: int = 1
    score_value: int = 100

    def take_damage(self, amount: int) -> bool:
        self.hp -= amount
        if self.hp <= 0:
            STATE.score += self.score_value
            play_sfx("explosion", self.x, volume=0.65)
            Explosion(self.x, self.y, scale=110.0 if self.score_value >= 250 else 95.0)
            if random.random() < 0.18:
                PowerUp(self.x, self.y)
            return True
        play_sfx("hit", self.x, volume=0.45)
        return False


class EnemyScout(Enemy):
    """Agile crimson interceptor flying in a sine-wave pattern."""

    def __init__(self, x: float, y: float, phase: float = 0.0) -> None:
        self.fpg = STATE.fpg
        self.graph = "enemy_scout"
        self.x = x
        self.y = y
        self.z = 0
        self.hp = 1
        self.score_value = 100
        self.base_x = x
        self.phase = phase

    def main(self):
        t = 0
        fire_timer = random.randint(25, 75)
        while self.y < HEIGHT + 20:
            self.y += 1.25
            self.x = self.base_x + math.sin(t * 0.08 + self.phase) * 26.0
            self.x = max(12.0, min(WIDTH - 12.0, self.x))

            hit = self.collision(PlayerLaser)
            if hit is not None:
                signal(hit, S_KILL)
                if self.take_damage(1):
                    return

            fire_timer -= 1
            if fire_timer <= 0 and 12 < self.y < HEIGHT - 60:
                gx, gy = self.get_point(1)
                EnemyBullet(gx, gy, 0.0, 2.4)
                play_sfx("enemy_shot", gx, volume=0.25)
                fire_timer = random.randint(55, 95)

            t += 1
            yield frame()


class EnemyHeavy(Enemy):
    """Armored magenta cruiser with twin cannons."""

    def __init__(self, x: float, y: float) -> None:
        self.fpg = STATE.fpg
        self.graph = "enemy_heavy"
        self.x = x
        self.y = y
        self.z = 2
        self.hp = 4
        self.score_value = 300
        self.vx = random.choice([-0.7, 0.7])

    def main(self):
        fire_timer = 35
        while self.y < HEIGHT + 24:
            self.y += 0.65
            self.x += self.vx
            if self.x < 24 or self.x > WIDTH - 24:
                self.vx = -self.vx

            hit = self.collision(PlayerLaser)
            if hit is not None:
                signal(hit, S_KILL)
                if self.take_damage(1):
                    return

            fire_timer -= 1
            if fire_timer <= 0 and 16 < self.y < HEIGHT - 70:
                # Fire aimed spread from twin cannons (control points 1 and 2)
                for cp_id, spread_vx in ((1, -0.55), (2, 0.55)):
                    gx, gy = self.get_point(cp_id)
                    EnemyBullet(gx, gy, spread_vx, 2.2)
                play_sfx("enemy_shot", self.x, volume=0.30)
                fire_timer = 70

            yield frame()


class PlayerShip(Process):
    """Player-controlled starfighter with banking, gun-barrel control points, and powerups."""

    def __init__(self) -> None:
        self.fpg = STATE.fpg
        self.graph = "player"
        self.x = WIDTH / 2.0
        self.y = HEIGHT - 32.0
        self.z = -2
        self.priority = 10
        self.weapon_level = 1
        self.invuln_frames = 45
        self.cooldown = 0
        STATE.player = self

    def main(self):
        while True:
            dx = 0.0
            dy = 0.0
            if key("left") or key("a"):
                dx -= 1.0
            if key("right") or key("d"):
                dx += 1.0
            if key("up") or key("w"):
                dy -= 1.0
            if key("down") or key("s"):
                dy += 1.0

            if dx != 0.0 and dy != 0.0:
                dx *= 0.7071
                dy *= 0.7071

            self.x = max(12.0, min(WIDTH - 12.0, self.x + dx * 3.0))
            self.y = max(24.0, min(HEIGHT - 14.0, self.y + dy * 2.6))

            if dx < -0.1:
                self.graph = "player_left"
            elif dx > 0.1:
                self.graph = "player_right"
            else:
                self.graph = "player"

            # Firing from control points
            if self.cooldown > 0:
                self.cooldown -= 1
            if (key("space") or key("z") or key("j")) and self.cooldown <= 0:
                gx, gy = self.get_point(1)
                PlayerLaser(gx, gy, 0.0, -6.8)
                if self.weapon_level >= 2:
                    lx, ly = self.get_point(2)
                    rx, ry = self.get_point(3)
                    PlayerLaser(lx, ly, -0.7, -6.4)
                    PlayerLaser(rx, ry, 0.7, -6.4)
                play_sfx("laser", gx, volume=0.45)
                self.cooldown = 7

            # Powerup pickup
            pup = self.collision(PowerUp)
            if pup is not None:
                signal(pup, S_KILL)
                self.weapon_level = min(2, self.weapon_level + 1)
                STATE.score += 150
                play_sfx("powerup", self.x, volume=0.60)

            # Damage check
            if self.invuln_frames > 0:
                self.invuln_frames -= 1
                self.alpha = 110 if (self.invuln_frames // 4) % 2 == 0 else 255
            else:
                self.alpha = 255
                threat = self.collision(EnemyBullet) or self.collision(Enemy)
                if threat is not None:
                    signal(threat, S_KILL)
                    play_sfx("hit", self.x, volume=0.75)
                    Explosion(self.x, self.y, scale=130.0)
                    STATE.lives -= 1
                    self.weapon_level = 1
                    if STATE.lives <= 0:
                        STATE.game_over = True
                        STATE.player = None
                        return
                    self.invuln_frames = 90

            yield frame()


class WorldRoot(Process):
    """Parent process owning all gameplay entities so tree signals freeze/reset the world."""

    def __init__(self) -> None:
        self.priority = 20

    def main(self):
        # 40 parallax star processes (ensuring 50+ simultaneous processes with enemies & bullets)
        for _ in range(26):
            Star(layer=0)
        for _ in range(14):
            Star(layer=1)

        PlayerShip()

        # Immediate opening wave so action begins on frame 1
        self._spawn_wave(1)

        tick = 0
        while True:
            tick += 1
            if tick % 90 == 0 and not STATE.game_over:
                STATE.wave += 1
                self._spawn_wave(STATE.wave)
            yield frame()

    def _spawn_wave(self, wave_num: int) -> None:
        count = min(10, 5 + wave_num)
        for i in range(count):
            sx = 32.0 + ((WIDTH - 64.0) * i / max(1, count - 1))
            sy = -12.0 - (i % 3) * 18.0
            EnemyScout(sx, sy, phase=i * 0.7)
        if wave_num >= 1:
            EnemyHeavy(WIDTH * 0.3, -24.0)
            EnemyHeavy(WIDTH * 0.7, -36.0)


class GameDirector(Process):
    """Top-level director handling HUD, pause (`S_FREEZE_TREE`), and restart (`S_KILL_TREE`)."""

    def __init__(self) -> None:
        self.priority = 100
        self.world: WorldRoot | None = None
        self.banner_text_id: int | None = None

    def _start_new_game(self) -> None:
        if self.world is not None:
            signal(self.world, S_KILL_TREE)
        if self.banner_text_id is not None:
            delete_text(self.banner_text_id)
            self.banner_text_id = None
        STATE.score = 0
        STATE.lives = 3
        STATE.wave = 1
        STATE.paused = False
        STATE.game_over = False
        self.world = WorldRoot()

    def main(self):
        set_clear_color(8, 10, 22)
        STATE.fpg = load_fpg(ASSETS_DIR / "sprites.dfpg")
        for sfx_name in ("laser", "enemy_shot", "explosion", "powerup", "hit"):
            STATE.sfx[sfx_name] = load_sound(SFX_DIR / f"{sfx_name}.wav")

        # Persistent dynamic HUD via write()
        write(6, 5, lambda: f"SCORE {STATE.score:06d}", color=(230, 245, 255), size=14)
        write(WIDTH // 2, 5, lambda: f"WAVE {STATE.wave}", color=(255, 220, 90), align="center", size=14)
        write(WIDTH - 6, 5, lambda: f"LIVES {STATE.lives}", color=(100, 235, 160), align="right", size=14)
        write(
            6,
            HEIGHT - 13,
            lambda: f"PROCS: {get_active_scheduler().process_count if get_active_scheduler() else 0}",
            color=(140, 160, 195),
            size=12,
        )
        write(
            WIDTH - 6,
            HEIGHT - 13,
            "ARROWS/WASD  SPACE:FIRE  P:PAUSE  R:RESET",
            color=(120, 140, 175),
            align="right",
            size=11,
        )

        self._start_new_game()

        while True:
            if key_pressed("escape"):
                exit_game()
                return

            if key_pressed("p") and not STATE.game_over and self.world is not None:
                STATE.paused = not STATE.paused
                if STATE.paused:
                    signal(self.world, S_FREEZE_TREE)
                    self.banner_text_id = write(
                        WIDTH // 2,
                        HEIGHT // 2,
                        "PAUSED — PRESS P TO RESUME",
                        color=(255, 235, 110),
                        align="center",
                        valign="middle",
                        size=18,
                    )
                else:
                    signal(self.world, S_WAKEUP_TREE)
                    if self.banner_text_id is not None:
                        delete_text(self.banner_text_id)
                        self.banner_text_id = None

            if STATE.game_over and self.banner_text_id is None:
                self.banner_text_id = write(
                    WIDTH // 2,
                    HEIGHT // 2,
                    "GAME OVER — PRESS R TO RESTART",
                    color=(255, 95, 105),
                    align="center",
                    valign="middle",
                    size=18,
                )

            if key_pressed("r"):
                self._start_new_game()

            yield frame()


if __name__ == "__main__":
    run(GameDirector, width=WIDTH, height=HEIGHT, fps=60, scale=3, title="Star Vanguard — Divyr Shmup Demo")
