"""Lumen Crypt — 2D Dynamic Lighting Dungeon Demo for Divyr.

Showcases Divyr's 2D dynamic lighting pipeline (`lightmap_2d.fs`) and VFX stack:
- Deep atmospheric ambient darkness (`set_ambient_2d`) with up to 16 simultaneous `Light2D` sources
- Flickering Explorer Lantern (toggle `WIDE` / `FOCUS` with `F`)
- Interactive Wall Braziers that ignite permanently when approached or hit by a Lumen Bolt
- Glowing Soul Crystals (cyan, emerald, gold) with pulsing colored point lights
- Flying Lumen Bolts (`SPACE` or Left Click) that illuminate dark corridors and banish Shadow Wisps
- Shadow Wisps with eerie violet auras patrolling and hunting through the dark
- Astral Exit Portal beacon unlocking once all crystals on a floor are collected
- Toggleable `bloom` (`B`) + `vignette` post-processing and 2D `ParticleEmitter` sparks
- Crisp window-space `.dui`/`.dcss` HUD unaffected by the 2D lightmap pass
"""

from __future__ import annotations

import math
import random
from dataclasses import dataclass, field
from pathlib import Path

from divyr import (
    FLAG_FLIP_H,
    FLAG_NONE,
    Fpg,
    Light2D,
    ParticleEmitter,
    Process,
    S_KILL,
    S_KILL_TREE,
    UIProcess,
    add_effect,
    add_light_2d,
    camera_shake,
    clear_effects,
    clear_lights_2d,
    exit_game,
    frame,
    get_runtime,
    hit_stop,
    key,
    key_pressed,
    load_fpg,
    load_sound,
    mouse_pos,
    mouse_pressed,
    play_sound,
    remove_effect,
    run,
    set_ambient_2d,
    set_clear_color,
    signal,
)

WIDTH = 320
HEIGHT = 192
TILE = 16
COLS = WIDTH // TILE  # 20
ROWS = HEIGHT // TILE  # 12

ASSETS_DIR = Path(__file__).resolve().parent / "assets"
SFX_DIR = ASSETS_DIR / "sfx"

# Map legend:
#   # = stone wall, P = carved pillar, . = stone floor, m = mossy floor
#   @ = player spawn, B = lit brazier, b = unlit brazier
#   C = cyan crystal, E = emerald crystal, G = gold crystal
#   W = shadow wisp, X = astral exit portal location
FLOORS: list[tuple[str, list[str]]] = [
    (
        "CAMARA DE LAS ASCUAS",
        [
            "####################",
            "#C..m....X....m..E##",
            "#..PP....m....PP...#",
            "#..Pb..m...m..bP..W#",
            "#......m...m.......#",
            "#m..W....G....m...m#",
            "#........m.........#",
            "#..Pb..m...m..bP...#",
            "#..PP....m....PP...#",
            "#E..m....B....m..C.#",
            "#........@.........#",
            "####################",
        ],
    ),
    (
        "SANCTUM OF ECHOES",
        [
            "####################",
            "#G.m..#..X..#..m..G#",
            "#..P..#.....#..P..W#",
            "#..b.....m.....b...#",
            "#....PP..m..PP.....#",
            "#C.m.PW..E..WP.m..C#",
            "#....PP.....PP.....#",
            "#..b.....m.....b...#",
            "#..P..#..m..#..P...#",
            "#..m..#..B..#..m.W.#",
            "#........@.........#",
            "####################",
        ],
    ),
]


def _remove_light(light: Light2D | None) -> None:
    if light is None:
        return
    rt = get_runtime()
    if rt is not None:
        rt.lighting_2d.remove_light(light)


def _pan(x: float) -> float:
    return max(-0.85, min(0.85, (x / WIDTH) * 2.0 - 1.0))


@dataclass
class GameState:
    floor: int = 1
    total_floors: int = len(FLOORS)
    score: int = 0
    crystals: int = 0
    total_crystals: int = 0
    braziers: int = 0
    total_braziers: int = 0
    hp: int = 3
    active_lights: int = 0
    lantern_focused: bool = False
    bloom_enabled: bool = True
    portal_open: bool = False
    victory: bool = False
    game_over: bool = False
    banner: str = ""
    fpg: Fpg | None = None
    solid_tiles: set[tuple[int, int]] = field(default_factory=set)
    spark_emitter: ParticleEmitter | None = None
    magic_emitter: ParticleEmitter | None = None
    player: Explorer | None = None
    portal_pos: tuple[float, float] = (WIDTH / 2.0, 24.0)
    active_bolts: int = 0
    sfx: dict[str, object] = field(default_factory=dict)

    @property
    def lantern_mode(self) -> str:
        return "FOCUS" if self.lantern_focused else "WIDE"

    @property
    def bloom_label(self) -> str:
        return "ON" if self.bloom_enabled else "OFF"


STATE = GameState()


def play_sfx(name: str, x: float = WIDTH / 2.0, volume: float = 0.58) -> None:
    snd = STATE.sfx.get(name)
    if snd is not None:
        play_sound(snd, volume=volume, pan=_pan(x))


def is_solid_pixel(px: float, py: float, radius: float = 5.0) -> bool:
    """Check if a circle/box around (px, py) overlaps any solid crypt wall or pillar."""
    for dx, dy in ((-radius, -radius), (radius, -radius), (-radius, radius), (radius, radius)):
        tx = int((px + dx) // TILE)
        ty = int((py + dy) // TILE)
        if tx < 0 or ty < 0 or tx >= COLS or ty >= ROWS:
            return True
        if (tx, ty) in STATE.solid_tiles:
            return True
    return False


def tile_center(tx: int, ty: int) -> tuple[float, float]:
    return (tx * TILE + TILE * 0.5, ty * TILE + TILE * 0.5)


class CryptTile(Process):
    """Static floor, wall, or pillar tile."""

    def __init__(self, tx: int, ty: int, graph: str, z: int) -> None:
        self.fpg = STATE.fpg
        self.graph = graph
        self.x, self.y = tile_center(tx, ty)
        self.z = z

    def main(self):
        while True:
            yield frame()


class Brazier(Process):
    """Interactive wall/floor brazier. Starts lit or unlit; ignites with flickering firelight."""

    def __init__(self, tx: int, ty: int, lit: bool = False) -> None:
        self.fpg = STATE.fpg
        self.x, self.y = tile_center(tx, ty)
        self.z = 5
        self.lit = lit
        self.graph = "brazier_on_1" if lit else "brazier_off"
        self.light: Light2D | None = None
        self._phase = random.uniform(0.0, math.tau)

    def ignite(self) -> None:
        if self.lit:
            return
        self.lit = True
        STATE.braziers += 1
        STATE.score += 150
        self.light = add_light_2d(
            self.x,
            self.y - 2.0,
            radius=82.0,
            color=(255, 162, 66),
            intensity=1.25,
            name=f"brazier_{int(self.x)}_{int(self.y)}",
        )
        play_sfx("ignite", self.x, volume=0.55)
        if STATE.spark_emitter is not None:
            STATE.spark_emitter.emit(16, x=self.x, y=self.y - 3.0)

    def main(self):
        if self.lit:
            STATE.braziers += 1
            self.light = add_light_2d(
                self.x,
                self.y - 2.0,
                radius=84.0,
                color=(255, 165, 70),
                intensity=1.25,
                name=f"brazier_{int(self.x)}_{int(self.y)}",
            )

        tick = 0
        try:
            while True:
                if self.lit:
                    self.graph = "brazier_on_1" if (tick // 8) % 2 == 0 else "brazier_on_2"
                    if self.light is not None:
                        flicker = math.sin(tick * 0.24 + self._phase) * 4.5 + math.sin(tick * 0.57 + self._phase) * 2.0
                        self.light.radius = 82.0 + flicker
                        self.light.intensity = 1.18 + 0.14 * math.sin(tick * 0.31 + self._phase)
                else:
                    self.graph = "brazier_off"
                    # Ignite automatically if the Explorer brings their lantern close
                    p = STATE.player
                    if p is not None and math.hypot(p.x - self.x, p.y - self.y) < 20.0:
                        self.ignite()
                tick += 1
                yield frame()
        finally:
            _remove_light(self.light)
            self.light = None


CRYSTAL_STYLES: dict[str, tuple[str, tuple[int, int, int], int]] = {
    "C": ("crystal_cyan", (75, 225, 255), 100),
    "E": ("crystal_emerald", (85, 250, 155), 150),
    "G": ("crystal_gold", (255, 222, 80), 250),
}


class SoulCrystal(Process):
    """Floating glowing crystal emitting a colored pulsing Light2D."""

    def __init__(self, tx: int, ty: int, kind: str) -> None:
        graph, color, points = CRYSTAL_STYLES[kind]
        self.fpg = STATE.fpg
        self.graph = graph
        self.base_x, self.base_y = tile_center(tx, ty)
        self.x = self.base_x
        self.y = self.base_y
        self.z = 0
        self.color = color
        self.points = points
        self.light: Light2D | None = None
        self._phase = random.uniform(0.0, math.tau)

    def main(self):
        self.light = add_light_2d(
            self.x,
            self.y,
            radius=52.0,
            color=self.color,
            intensity=0.95,
            name=f"crystal_{int(self.base_x)}_{int(self.base_y)}",
        )
        tick = 0
        try:
            while True:
                bob = math.sin(tick * 0.1 + self._phase) * 2.0
                self.y = self.base_y + bob
                if self.light is not None:
                    self.light.x = self.x
                    self.light.y = self.y
                    self.light.radius = 48.0 + math.sin(tick * 0.12 + self._phase) * 7.0
                    self.light.intensity = 0.88 + 0.18 * math.sin(tick * 0.14 + self._phase)
                tick += 1
                yield frame()
        finally:
            _remove_light(self.light)
            self.light = None


class ShadowWisp(Process):
    """Spectral enemy with an eerie violet Light2D aura that patrols and hunts in the dark."""

    def __init__(self, tx: int, ty: int) -> None:
        self.fpg = STATE.fpg
        self.graph = "wisp_1"
        self.home_x, self.home_y = tile_center(tx, ty)
        self.x = self.home_x
        self.y = self.home_y
        self.z = -5
        self.light: Light2D | None = None
        self._phase = random.uniform(0.0, math.tau)
        self._patrol_angle = random.uniform(0.0, math.tau)

    def main(self):
        self.light = add_light_2d(
            self.x,
            self.y,
            radius=46.0,
            color=(188, 76, 255),
            intensity=0.85,
            name=f"wisp_{int(self.home_x)}_{int(self.home_y)}",
        )
        tick = 0
        try:
            while True:
                self.graph = "wisp_1" if (tick // 12) % 2 == 0 else "wisp_2"
                if not (STATE.victory or STATE.game_over):
                    p = STATE.player
                    dx = dy = 0.0
                    speed = 0.42
                    if p is not None:
                        dist = math.hypot(p.x - self.x, p.y - self.y)
                        if dist < 88.0 and dist > 1.0:
                            # Chase player slowly through the shadows
                            dx = (p.x - self.x) / dist * 0.62
                            dy = (p.y - self.y) / dist * 0.62
                        else:
                            self._patrol_angle += 0.025
                            target_x = self.home_x + math.cos(self._patrol_angle) * 24.0
                            target_y = self.home_y + math.sin(self._patrol_angle * 0.8) * 16.0
                            pd = max(1.0, math.hypot(target_x - self.x, target_y - self.y))
                            dx = (target_x - self.x) / pd * speed
                            dy = (target_y - self.y) / pd * speed

                    if not is_solid_pixel(self.x + dx, self.y, radius=4.5):
                        self.x += dx
                    if not is_solid_pixel(self.x, self.y + dy, radius=4.5):
                        self.y += dy

                if self.light is not None:
                    self.light.x = self.x
                    self.light.y = self.y
                    self.light.radius = 44.0 + math.sin(tick * 0.16 + self._phase) * 6.0
                    self.light.intensity = 0.78 + 0.22 * math.sin(tick * 0.2 + self._phase)

                tick += 1
                yield frame()
        finally:
            _remove_light(self.light)
            self.light = None


class LumenBolt(Process):
    """Bright flying light orb cast by the Explorer; illuminates corridors, ignites braziers, banishes wisps."""

    def __init__(self, x: float, y: float, vx: float, vy: float) -> None:
        self.fpg = STATE.fpg
        self.graph = "bolt_1"
        self.x = x
        self.y = y
        self.z = -15
        self.vx = vx
        self.vy = vy
        self.light: Light2D | None = None

    def main(self):
        STATE.active_bolts += 1
        self.light = add_light_2d(
            self.x,
            self.y,
            radius=68.0,
            color=(140, 240, 255),
            intensity=1.45,
            name="lumen_bolt",
        )
        try:
            for tick in range(52):
                self.graph = "bolt_1" if (tick // 4) % 2 == 0 else "bolt_2"
                nx = self.x + self.vx
                ny = self.y + self.vy

                if is_solid_pixel(nx, ny, radius=2.5):
                    if STATE.spark_emitter is not None:
                        STATE.spark_emitter.emit(10, x=self.x, y=self.y)
                    return

                self.x = nx
                self.y = ny
                if self.light is not None:
                    self.light.x = self.x
                    self.light.y = self.y
                    fade = 1.0 if tick < 38 else max(0.2, (52 - tick) / 14.0)
                    self.light.radius = 68.0 * fade
                    self.light.intensity = 1.45 * fade

                # Ignite any unlit brazier it passes through
                brazier = self.collision(Brazier)
                if isinstance(brazier, Brazier) and not brazier.lit:
                    brazier.ignite()

                # Banish Shadow Wisp on contact
                wisp = self.collision(ShadowWisp)
                if isinstance(wisp, ShadowWisp):
                    play_sfx("banish", wisp.x, volume=0.62)
                    camera_shake(intensity=2.4, duration_frames=8)
                    hit_stop(2)
                    if STATE.magic_emitter is not None:
                        STATE.magic_emitter.emit(20, x=wisp.x, y=wisp.y)
                    signal(wisp, S_KILL)
                    STATE.score += 300
                    return

                yield frame()
        finally:
            STATE.active_bolts = max(0, STATE.active_bolts - 1)
            _remove_light(self.light)
            self.light = None


class ExitPortal(Process):
    """Astral portal that manifests once all Soul Crystals on the floor are collected."""

    def __init__(self, x: float, y: float) -> None:
        self.fpg = STATE.fpg
        self.graph = "portal_1"
        self.x = x
        self.y = y
        self.z = -2
        self.light: Light2D | None = None

    def main(self):
        self.light = add_light_2d(
            self.x,
            self.y,
            radius=96.0,
            color=(120, 235, 255),
            intensity=1.5,
            name="exit_portal",
        )
        play_sfx("portal", self.x, volume=0.65)
        if STATE.magic_emitter is not None:
            STATE.magic_emitter.emit(24, x=self.x, y=self.y)
        tick = 0
        try:
            while True:
                self.graph = "portal_1" if (tick // 10) % 2 == 0 else "portal_2"
                if self.light is not None:
                    self.light.radius = 92.0 + math.sin(tick * 0.14) * 14.0
                    self.light.intensity = 1.35 + 0.25 * math.sin(tick * 0.18)
                tick += 1
                yield frame()
        finally:
            _remove_light(self.light)
            self.light = None


class Explorer(Process):
    """Playable crypt explorer carrying a dynamic flickering lantern and casting Lumen Bolts."""

    SPEED = 1.45

    def __init__(self, tx: int, ty: int) -> None:
        self.fpg = STATE.fpg
        self.graph = "hero_1"
        self.x, self.y = tile_center(tx, ty)
        self.z = -10
        self.facing_x = 1.0
        self.facing_y = 0.0
        self.invuln = 0
        self.cooldown = 0
        self.light: Light2D | None = None

    def main(self):
        STATE.player = self
        self.light = add_light_2d(
            self.x,
            self.y,
            radius=110.0,
            color=(255, 214, 138),
            intensity=1.35,
            name="player_lantern",
        )
        tick = 0
        try:
            while True:
                if STATE.victory or STATE.game_over:
                    self.graph = "hero_1"
                    if self.light is not None:
                        self.light.x = self.x
                        self.light.y = self.y
                    yield frame()
                    continue

                # 1. Movement input
                mx = 0.0
                my = 0.0
                if key("left") or key("a"):
                    mx -= 1.0
                if key("right") or key("d"):
                    mx += 1.0
                if key("up") or key("w"):
                    my -= 1.0
                if key("down") or key("s"):
                    my += 1.0

                moving = mx != 0.0 or my != 0.0
                if moving:
                    length = math.hypot(mx, my)
                    mx /= length
                    my /= length
                    self.facing_x = mx
                    self.facing_y = my
                    if mx < -0.1:
                        self.flags = FLAG_FLIP_H
                    elif mx > 0.1:
                        self.flags = FLAG_NONE

                    vx = mx * self.SPEED
                    vy = my * self.SPEED
                    if not is_solid_pixel(self.x + vx, self.y, radius=5.0):
                        self.x += vx
                    if not is_solid_pixel(self.x, self.y + vy, radius=5.0):
                        self.y += vy
                    self.graph = "hero_1" if (tick // 10) % 2 == 0 else "hero_2"
                else:
                    self.graph = "hero_1"

                # 2. Update dynamic lantern light (attached to lantern hand offset)
                if self.light is not None:
                    hand_dx = -4.0 if self.flags == FLAG_FLIP_H else 4.0
                    self.light.x = self.x + hand_dx
                    self.light.y = self.y
                    flicker = math.sin(tick * 0.21) * 4.0 + math.sin(tick * 0.53) * 1.8
                    if STATE.lantern_focused:
                        self.light.radius = 74.0 + flicker * 0.6
                        self.light.color = (225, 244, 255)
                        self.light.intensity = 1.65 + 0.08 * math.sin(tick * 0.27)
                    else:
                        self.light.radius = 114.0 + flicker
                        self.light.color = (255, 206, 128)
                        self.light.intensity = 1.28 + 0.09 * math.sin(tick * 0.27)

                # 3. Cast Lumen Bolt (SPACE or Left Click)
                if self.cooldown > 0:
                    self.cooldown -= 1
                fire_space = key_pressed("space")
                fire_click = mouse_pressed()[0]
                if (fire_space or fire_click) and self.cooldown == 0 and STATE.active_bolts < 2:
                    if fire_click:
                        mpx, mpy = mouse_pos()
                        dx = mpx - self.x
                        dy = mpy - self.y
                        d = math.hypot(dx, dy)
                        if d > 1.0:
                            dir_x, dir_y = dx / d, dy / d
                        else:
                            dir_x, dir_y = self.facing_x, self.facing_y
                    else:
                        dir_x, dir_y = self.facing_x, self.facing_y

                    LumenBolt(self.x + dir_x * 8.0, self.y + dir_y * 8.0, dir_x * 3.1, dir_y * 3.1)
                    play_sfx("flare", self.x, volume=0.52)
                    if STATE.spark_emitter is not None:
                        STATE.spark_emitter.emit(6, x=self.x + dir_x * 6.0, y=self.y + dir_y * 6.0)
                    self.cooldown = 16

                # 4. Collect Soul Crystals
                crystal = self.collision(SoulCrystal)
                if isinstance(crystal, SoulCrystal):
                    play_sfx("crystal", crystal.x, volume=0.6)
                    if STATE.magic_emitter is not None:
                        STATE.magic_emitter.emit(16, x=crystal.x, y=crystal.y)
                    STATE.crystals += 1
                    STATE.score += crystal.points
                    signal(crystal, S_KILL)

                    if STATE.crystals >= STATE.total_crystals and not STATE.portal_open:
                        STATE.portal_open = True
                        ExitPortal(*STATE.portal_pos)

                # 5. Shadow Wisp damage check
                if self.invuln > 0:
                    self.invuln -= 1
                    self.alpha = 110 if (self.invuln // 4) % 2 == 0 else 255
                else:
                    self.alpha = 255
                    wisp = self.collision(ShadowWisp)
                    if isinstance(wisp, ShadowWisp):
                        STATE.hp -= 1
                        play_sfx("hurt", self.x, volume=0.65)
                        camera_shake(intensity=3.2, duration_frames=12)
                        hit_stop(3)
                        if STATE.hp <= 0:
                            STATE.game_over = True
                            STATE.banner = "CONSUMED BY SHADOW — PRESS R TO RETRY"
                        else:
                            self.invuln = 65

                tick += 1
                yield frame()
        finally:
            if STATE.player is self:
                STATE.player = None
            _remove_light(self.light)
            self.light = None


class CryptFloor(Process):
    """Owns all tiles, braziers, crystals, wisps, and the player for the active floor."""

    def __init__(self, floor_index: int) -> None:
        super().__init__(priority=20)
        self.floor_index = floor_index

    def main(self):
        clear_lights_2d()
        set_ambient_2d((22, 24, 42))

        STATE.solid_tiles.clear()
        STATE.crystals = 0
        STATE.total_crystals = 0
        STATE.braziers = 0
        STATE.total_braziers = 0
        STATE.portal_open = False
        STATE.active_bolts = 0

        STATE.spark_emitter = ParticleEmitter(
            mode="2d",
            max_particles=120,
            speed=(14.0, 48.0),
            gravity=20.0,
            lifetime=(0.22, 0.55),
            size_start=3.0,
            size_end=1.0,
            color_start=(255, 232, 120),
            color_end=(255, 96, 36),
            z_order=-30,
        )
        STATE.magic_emitter = ParticleEmitter(
            mode="2d",
            max_particles=120,
            speed=(18.0, 56.0),
            gravity=0.0,
            lifetime=(0.25, 0.65),
            size_start=3.5,
            size_end=1.0,
            color_start=(135, 245, 255),
            color_end=(190, 90, 255),
            z_order=-30,
        )

        _title, grid = FLOORS[self.floor_index]
        for ty, row in enumerate(grid):
            for tx, ch in enumerate(row):
                if ch == "#":
                    STATE.solid_tiles.add((tx, ty))
                    CryptTile(tx, ty, "wall_brick", z=40)
                elif ch == "P":
                    STATE.solid_tiles.add((tx, ty))
                    CryptTile(tx, ty, "wall_pillar", z=40)
                else:
                    floor_graph = "floor_moss" if ch == "m" else "floor_stone"
                    CryptTile(tx, ty, floor_graph, z=80)
                    if ch == "@":
                        Explorer(tx, ty)
                    elif ch == "B":
                        STATE.total_braziers += 1
                        Brazier(tx, ty, lit=True)
                    elif ch == "b":
                        STATE.total_braziers += 1
                        Brazier(tx, ty, lit=False)
                    elif ch in CRYSTAL_STYLES:
                        STATE.total_crystals += 1
                        SoulCrystal(tx, ty, ch)
                    elif ch == "W":
                        ShadowWisp(tx, ty)
                    elif ch == "X":
                        STATE.portal_pos = tile_center(tx, ty)

        while True:
            rt = get_runtime()
            if rt is not None:
                STATE.active_lights = rt.lighting_2d.count
            yield frame()


class CryptHud(UIProcess):
    """Crisp window-space `.dui` HUD drawn above the 2D lightmap & post-processing."""

    def main(self):
        self.load_ui("assets/ui/hud.dui", z=-500, coordinate_space="window")
        self.ui.bind(STATE)
        banner_box = self.ui.query("#banner-box")

        while True:
            if banner_box is not None:
                banner_box.toggle_class("hidden", not bool(STATE.banner))
            yield frame()


class CryptDirector(Process):
    """Top-level director managing assets, lighting/bloom toggles, floor progression, and restart."""

    def __init__(self) -> None:
        super().__init__(priority=100)
        self.active_floor: CryptFloor | None = None

    def _apply_post_effects(self) -> None:
        clear_effects()
        if STATE.bloom_enabled:
            add_effect("bloom", intensity=0.55, threshold=0.62)
        add_effect("vignette", intensity=0.35)

    def _load_floor(self, floor_idx: int, reset_run: bool = False) -> None:
        if self.active_floor is not None:
            signal(self.active_floor, S_KILL_TREE)
        if reset_run:
            STATE.score = 0
            STATE.hp = 3
            STATE.victory = False
            STATE.game_over = False
            STATE.banner = ""
        STATE.floor = floor_idx + 1
        self._apply_post_effects()
        self.active_floor = CryptFloor(floor_idx)

    def main(self):
        set_clear_color(10, 12, 22)
        STATE.fpg = load_fpg(ASSETS_DIR / "sprites.dfpg")
        for sfx_name in ("flare", "ignite", "crystal", "banish", "hurt", "portal"):
            STATE.sfx[sfx_name] = load_sound(SFX_DIR / f"{sfx_name}.wav")

        CryptHud()
        self._load_floor(0, reset_run=True)

        while True:
            if key_pressed("escape"):
                exit_game()
                return
            if key_pressed("r"):
                self._load_floor(0, reset_run=True)
            if key_pressed("f"):
                STATE.lantern_focused = not STATE.lantern_focused
            if key_pressed("b"):
                STATE.bloom_enabled = not STATE.bloom_enabled
                if STATE.bloom_enabled:
                    add_effect("bloom", intensity=0.55, threshold=0.62)
                else:
                    remove_effect("bloom")

            # Advance floor or win when Explorer steps into the open Astral Portal
            if STATE.portal_open and not STATE.victory and not STATE.game_over and STATE.player is not None:
                px, py = STATE.player.x, STATE.player.y
                tx, ty = STATE.portal_pos
                if math.hypot(px - tx, py - ty) < 12.0:
                    STATE.score += 500
                    if STATE.floor < len(FLOORS):
                        self._load_floor(STATE.floor, reset_run=False)
                    else:
                        STATE.victory = True
                        STATE.banner = "CRYPT ILLUMINATED! PRESS R TO PLAY AGAIN"
                        play_sfx("portal", tx, volume=0.72)

            yield frame()


if __name__ == "__main__":
    run(
        CryptDirector,
        width=WIDTH,
        height=HEIGHT,
        fps=60,
        scale=4,
        title="Lumen Crypt — Divyr 2D Dynamic Lighting Demo",
        mode="2d",
    )
