"""Pixel Quest — 2D Side-Scrolling Platformer example for Divyr.

Demonstrates:
- Multi-layer Tilemap JSON with parallax background (`Tilemap.load`)
- Smooth-following `Scroll` / `Camera` (`start_scroll(..., target=hero, smoothing=0.14)`)
- Control points (`get_point(1)` = feet, `get_point(2)` = head) for tilemap collision
- Sprite animations & horizontal flipping (`FLAG_FLIP_H`) via `yield frame()`
- Coin collection with particle bursts, patrolling slime enemies, goal flag
- Tree signals (`S_FREEZE_TREE`, `S_WAKEUP_TREE`, `S_KILL_TREE`) for pause & restart
- Dynamic HUD via `write()`
"""

from __future__ import annotations

import math
from pathlib import Path

from divyr import (
    FLAG_FLIP_H,
    FLAG_NONE,
    Fpg,
    Process,
    S_FREEZE_TREE,
    S_KILL,
    S_KILL_TREE,
    S_WAKEUP_TREE,
    Tilemap,
    delete_text,
    exit_game,
    frame,
    get_scroll,
    key,
    key_pressed,
    load_fpg,
    load_sound,
    play_sound,
    run,
    set_clear_color,
    signal,
    start_scroll,
    stop_scroll,
    write,
)

WIDTH = 320
HEIGHT = 180
ASSETS_DIR = Path(__file__).resolve().parent / "assets"
SFX_DIR = ASSETS_DIR / "sfx"


def pan_from_world_x(world_x: float) -> float:
    """Compute gentle stereo pan (-0.85..+0.85) from world X relative to Scroll 0 camera."""
    scroll = get_scroll(0)
    cam_x = scroll.camera.x if scroll is not None else 0.0
    screen_x = world_x - cam_x
    return max(-0.85, min(0.85, (screen_x / WIDTH) * 2.0 - 1.0))


class LevelState:
    def __init__(self) -> None:
        self.score: int = 0
        self.coins: int = 0
        self.total_coins: int = 0
        self.lives: int = 3
        self.paused: bool = False
        self.victory: bool = False
        self.game_over: bool = False
        self.fpg: Fpg | None = None
        self.tilemap: Tilemap | None = None
        self.hero: Hero | None = None
        self.sfx: dict[str, object] = {}


STATE = LevelState()


def play_sfx(name: str, world_x: float | None = None, volume: float = 0.6) -> None:
    snd = STATE.sfx.get(name)
    if snd is not None:
        pan = pan_from_world_x(world_x) if world_x is not None else 0.0
        play_sound(snd, volume=volume, pan=pan)


class Sparkle(Process):
    """Short-lived golden pickup / stomp particle."""

    def __init__(self, x: float, y: float, vx: float, vy: float) -> None:
        self.fpg = STATE.fpg
        self.graph = "sparkle"
        self.scroll_id = 0
        self.x = x
        self.y = y
        self.z = -15
        self.vx = vx
        self.vy = vy

    def main(self):
        for step in range(18):
            self.x += self.vx
            self.y += self.vy
            self.vy += 0.08
            self.alpha = max(0, 255 - step * 14)
            self.angle = (self.angle + 15) % 360
            yield frame()


def spawn_burst(x: float, y: float, count: int = 6) -> None:
    for i in range(count):
        ang = (math.tau * i) / count
        Sparkle(x, y, math.cos(ang) * 1.6, math.sin(ang) * 1.6 - 0.8)


class Coin(Process):
    """Spinning collectible golden coin."""

    def __init__(self, col: int, row: int) -> None:
        self.fpg = STATE.fpg
        self.graph = "coin_1"
        self.scroll_id = 0
        self.x = col * 16 + 8.0
        self.y = row * 16 + 8.0
        self.base_y = self.y
        self.z = -2

    def main(self):
        t = 0
        while True:
            self.graph = "coin_1" if (t // 10) % 2 == 0 else "coin_2"
            self.y = self.base_y + math.sin(t * 0.1) * 2.0
            t += 1
            yield frame()


class Slime(Process):
    """Patrolling purple slime that reverses at walls and platform ledges."""

    def __init__(self, col: int, row: int, direction: int = -1) -> None:
        self.fpg = STATE.fpg
        self.graph = "slime_1"
        self.scroll_id = 0
        self.x = col * 16 + 8.0
        self.y = row * 16 + 10.0
        self.z = -3
        self.vx = 0.65 * direction

    def main(self):
        t = 0
        tmap = STATE.tilemap
        while True:
            self.graph = "slime_1" if (t // 14) % 2 == 0 else "slime_2"
            self.flags = FLAG_FLIP_H if self.vx > 0 else FLAG_NONE

            if tmap is not None:
                next_x = self.x + self.vx
                fx, fy = self.get_point(1)  # feet control point
                look_ahead_x = fx + (7.0 if self.vx > 0 else -7.0)
                hit_wall = tmap.is_solid(look_ahead_x, self.y)
                has_ground_ahead = tmap.is_solid(look_ahead_x, fy + 4.0)
                if hit_wall or not has_ground_ahead or next_x < 12 or next_x > tmap.pixel_width - 12:
                    self.vx = -self.vx
                else:
                    self.x = next_x

            t += 1
            yield frame()


class GoalFlag(Process):
    """Waving goal flag at the end of the level."""

    def __init__(self, col: int, row: int) -> None:
        self.fpg = STATE.fpg
        self.graph = "flag_1"
        self.scroll_id = 0
        self.x = col * 16 + 8.0
        self.y = row * 16 + 4.0
        self.z = -1

    def main(self):
        t = 0
        while True:
            self.graph = "flag_1" if (t // 12) % 2 == 0 else "flag_2"
            t += 1
            yield frame()


class Hero(Process):
    """Playable platformer hero using `get_point(1/2)` for feet/head tilemap collision."""

    GRAVITY = 0.24
    MAX_FALL = 5.0
    MOVE_SPEED = 2.0
    JUMP_SPEED = -4.8

    def __init__(self, spawn_x: float = 40.0, spawn_y: float = 140.0) -> None:
        self.fpg = STATE.fpg
        self.graph = "hero_idle"
        self.scroll_id = 0
        self.spawn_x = spawn_x
        self.spawn_y = spawn_y
        self.x = spawn_x
        self.y = spawn_y
        self.z = -5
        self.priority = 10
        self.vx = 0.0
        self.vy = 0.0
        self.on_ground = False
        self.invuln = 0
        STATE.hero = self

    def _respawn_or_die(self) -> bool:
        play_sfx("hurt", self.x, volume=0.65)
        STATE.lives -= 1
        spawn_burst(self.x, self.y, count=8)
        if STATE.lives <= 0:
            STATE.game_over = True
            return True
        self.x = self.spawn_x
        self.y = self.spawn_y
        self.vx = 0.0
        self.vy = 0.0
        self.invuln = 75
        return False

    def main(self):
        anim_tick = 0
        tmap = STATE.tilemap
        assert tmap is not None

        while True:
            # 1. Horizontal input
            move = 0.0
            if key("left") or key("a"):
                move -= 1.0
                self.flags = FLAG_FLIP_H
            if key("right") or key("d"):
                move += 1.0
                self.flags = FLAG_NONE
            self.vx = move * self.MOVE_SPEED

            # 2. Horizontal movement + wall collision
            if self.vx != 0.0:
                next_x = max(8.0, min(tmap.pixel_width - 8.0, self.x + self.vx))
                side_x = next_x + (5.0 if self.vx > 0 else -5.0)
                if not (tmap.is_solid(side_x, self.y - 4.0) or tmap.is_solid(side_x, self.y + 4.0)):
                    self.x = next_x

            # 3. Jump & gravity
            if self.on_ground and (key_pressed("space") or key_pressed("up") or key_pressed("w") or key_pressed("z")):
                self.vy = self.JUMP_SPEED
                self.on_ground = False
                play_sfx("jump", self.x, volume=0.50)

            self.vy = min(self.MAX_FALL, self.vy + self.GRAVITY)
            self.y += self.vy

            # 4. Vertical tilemap collision using control points 1 (feet) & 2 (head)
            self.on_ground = False
            if self.vy >= 0.0:
                fx, fy = self.get_point(1)
                if tmap.is_solid(fx - 4.0, fy) or tmap.is_solid(fx + 4.0, fy):
                    tile_row = int(fy // tmap.tile_size)
                    self.y = tile_row * tmap.tile_size - 7.0
                    self.vy = 0.0
                    self.on_ground = True
            else:
                hx, hy = self.get_point(2)
                if tmap.is_solid(hx - 4.0, hy) or tmap.is_solid(hx + 4.0, hy):
                    tile_row = int(hy // tmap.tile_size)
                    self.y = (tile_row + 1) * tmap.tile_size + 7.0
                    self.vy = 0.0

            # Pit fall check
            if self.y > tmap.pixel_height + 24:
                if self._respawn_or_die():
                    return

            # 5. Sprite animation
            if not self.on_ground:
                self.graph = "hero_jump"
            elif abs(self.vx) > 0.1:
                anim_tick += 1
                self.graph = "hero_run1" if (anim_tick // 8) % 2 == 0 else "hero_run2"
            else:
                self.graph = "hero_idle"

            # 6. Collect coins
            coin = self.collision(Coin)
            if coin is not None:
                play_sfx("coin", coin.x, volume=0.55)
                spawn_burst(coin.x, coin.y, count=6)
                signal(coin, S_KILL)
                STATE.coins += 1
                STATE.score += 100

            # 7. Enemy interaction (stomp from above vs side hit)
            if self.invuln > 0:
                self.invuln -= 1
                self.alpha = 110 if (self.invuln // 4) % 2 == 0 else 255
            else:
                self.alpha = 255
                slime = self.collision(Slime)
                if slime is not None:
                    if self.vy > 0.0 and self.y < slime.y - 2.0:
                        play_sfx("stomp", slime.x, volume=0.65)
                        spawn_burst(slime.x, slime.y, count=8)
                        signal(slime, S_KILL)
                        STATE.score += 250
                        self.vy = -3.6
                    else:
                        if self._respawn_or_die():
                            return

            # 8. Goal flag check
            flag = self.collision(GoalFlag)
            if flag is not None and not STATE.victory:
                STATE.victory = True
                STATE.score += 1000
                play_sfx("win", None, volume=0.75)
                spawn_burst(flag.x, flag.y, count=12)

            yield frame()


class LevelWorld(Process):
    """Owns all level entities so pause/reset can use `S_FREEZE_TREE` / `S_KILL_TREE`."""

    def __init__(self) -> None:
        self.priority = 20

    def main(self):
        hero = Hero(spawn_x=36.0, spawn_y=140.0)
        start_scroll(0, tilemap=STATE.tilemap, target=hero, smoothing=0.14)

        # Place coins along platforms and arcs
        coin_positions = [
            (7, 6), (8, 6),
            (13, 5), (14, 5), (15, 5), (16, 5),
            (21, 7), (22, 7),
            (25, 5), (26, 5),
            (33, 6), (34, 6),
            (38, 4), (39, 4),
            (42, 9),
        ]
        STATE.total_coins = len(coin_positions)
        for col, row in coin_positions:
            Coin(col, row)

        # Patrolling slimes on ground and elevated ledges
        Slime(10, 9, direction=-1)
        Slime(15, 5, direction=1)
        Slime(24, 9, direction=-1)
        Slime(34, 6, direction=1)
        Slime(39, 9, direction=-1)

        # Goal flag near the right end of the level
        GoalFlag(44, 9)

        while True:
            yield frame()


class PlatformerDirector(Process):
    """Top-level game director managing HUD, pause, victory, and restart."""

    def __init__(self) -> None:
        self.priority = 100
        self.world: LevelWorld | None = None
        self.banner_id: int | None = None

    def _clear_banner(self) -> None:
        if self.banner_id is not None:
            delete_text(self.banner_id)
            self.banner_id = None

    def _start_level(self) -> None:
        if self.world is not None:
            signal(self.world, S_KILL_TREE)
            stop_scroll(0)
        self._clear_banner()
        STATE.score = 0
        STATE.coins = 0
        STATE.lives = 3
        STATE.paused = False
        STATE.victory = False
        STATE.game_over = False
        self.world = LevelWorld()

    def main(self):
        set_clear_color(92, 168, 232)  # crisp daytime sky blue
        STATE.fpg = load_fpg(ASSETS_DIR / "platformer.dfpg")
        STATE.tilemap = Tilemap.load(ASSETS_DIR / "level1.tilemap.json", fpg=STATE.fpg)
        for sfx_name in ("jump", "coin", "stomp", "hurt", "win"):
            STATE.sfx[sfx_name] = load_sound(SFX_DIR / f"{sfx_name}.wav")

        # Persistent HUD
        write(6, 5, lambda: f"SCORE {STATE.score:05d}", color=(255, 255, 255), size=14)
        write(
            WIDTH // 2,
            5,
            lambda: f"COINS {STATE.coins}/{STATE.total_coins}",
            color=(255, 230, 80),
            align="center",
            size=14,
        )
        write(WIDTH - 6, 5, lambda: f"LIVES {STATE.lives}", color=(120, 250, 150), align="right", size=14)
        write(
            WIDTH // 2,
            HEIGHT - 12,
            "ARROWS/WASD: MOVE  SPACE: JUMP  P: PAUSE  R: RESTART",
            color=(235, 245, 255),
            align="center",
            size=11,
        )

        self._start_level()

        while True:
            if key_pressed("escape"):
                exit_game()
                return

            if key_pressed("p") and not STATE.game_over and not STATE.victory and self.world is not None:
                STATE.paused = not STATE.paused
                if STATE.paused:
                    signal(self.world, S_FREEZE_TREE)
                    self.banner_id = write(
                        WIDTH // 2,
                        HEIGHT // 2,
                        "PAUSED — PRESS P",
                        color=(255, 240, 110),
                        align="center",
                        valign="middle",
                        size=18,
                    )
                else:
                    signal(self.world, S_WAKEUP_TREE)
                    self._clear_banner()

            if STATE.victory and self.banner_id is None:
                self.banner_id = write(
                    WIDTH // 2,
                    HEIGHT // 2,
                    "LEVEL CLEAR! PRESS R TO PLAY AGAIN",
                    color=(120, 255, 160),
                    align="center",
                    valign="middle",
                    size=16,
                )

            if STATE.game_over and self.banner_id is None:
                self.banner_id = write(
                    WIDTH // 2,
                    HEIGHT // 2,
                    "GAME OVER — PRESS R TO RETRY",
                    color=(255, 95, 105),
                    align="center",
                    valign="middle",
                    size=18,
                )

            if key_pressed("r"):
                self._start_level()

            yield frame()


if __name__ == "__main__":
    run(PlatformerDirector, width=WIDTH, height=HEIGHT, fps=60, scale=3, title="Pixel Quest — Divyr Platformer Demo")
