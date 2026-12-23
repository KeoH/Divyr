"""Styx Arena — Supergiant-inspired Isometric Roguelite Prototype for Divyr v0.10.0.

Demonstrates:
- Blender 5.3 headless-baked isometric sprites (`assets/styx_sprites.dfpg`) with `AnimationClip` frame events
- Adaptive 3-stem soundtrack (`play_music_stems` / `set_music_mix`) switching smoothly between
  exploration, combat, Boon Altar, and Transistor-style `Turn()` tactical pause (`S_FREEZE_TREE`)
- Snappy Hades-style combat: 8-frame input buffer, dash-canceling with i-frames + `spawn_afterimage()`,
  3-hit sword combo with `TrailRenderer`, `hit_stop()`, `camera_shake()`, `flash()`, and `ParticleEmitter`
- Ground-projected enemy attack warnings (`add_telegraph` cone & circle decals)
- Modular Boon build-crafting system (Zeus / Hestia / Athena) with `.dui`/`.dcss` UI cards
- Priority-based Reactive Narrator (Bastion/Hades-style) commenting dynamically on player actions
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
    ParticleEmitter,
    Process,
    Rect,
    S_FREEZE_TREE,
    S_KILL,
    S_KILL_TREE,
    S_WAKEUP_TREE,
    Surface,
    TrailRenderer,
    UIProcess,
    add_effect,
    add_light_2d,
    add_telegraph,
    camera_shake,
    clear_effects,
    clear_lights_2d,
    create_fpg,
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
    play_music_stems,
    play_sound,
    run,
    set_ambient_2d,
    set_clear_color,
    set_music_mix,
    signal,
    stop_music_stems,
)

WIDTH = 640
HEIGHT = 360
ARENA_LEFT = 104.0
ARENA_RIGHT = 536.0
ARENA_TOP = 54.0
ARENA_BOTTOM = 296.0

DEMO_DIR = Path(__file__).resolve().parent
ASSETS_DIR = DEMO_DIR / "assets"
MUSIC_DIR = ASSETS_DIR / "music"
SFX_DIR = ASSETS_DIR / "sfx"
UI_PATH = DEMO_DIR / "ui" / "hud.dui"


# ---- 1. Reactive Narrator (Greg Kasavin-inspired Priority Dialogue Engine) ----


@dataclass
class DialogueRule:
    id: str
    priority: int
    speaker: str
    text: str
    once: bool = True


class NarrativeDirector:
    """Evaluates contextual rules by priority so the narrator reacts to live gameplay."""

    def __init__(self) -> None:
        self.seen: set[str] = set()
        self.current_speaker: str = "EL NARRADOR"
        self.current_text: str = "Las losas del Estigia tiemblan bajo tus pasos..."
        self.hold_frames: int = 180
        self._rules: dict[str, DialogueRule] = {
            "intro": DialogueRule(
                "intro", 100, "EL NARRADOR",
                "Otro intento de cruzar la Camara de las Cenizas. Empuna tu filo.",
            ),
            "first_dash": DialogueRule(
                "first_dash", 70, "EL NARRADOR",
                "Rapido como un relampago. Los espectros apenas ven tu estela.",
            ),
            "first_kill": DialogueRule(
                "first_kill", 75, "EL NARRADOR",
                "El primero cae en polvo y brasas. Quedan mas aguardando.",
            ),
            "turn_mode": DialogueRule(
                "turn_mode", 80, "TRANSISTOR // ECOS",
                "El tiempo se detiene. Observa sus telegrafias y elige tu siguiente golpe.",
            ),
            "hurt": DialogueRule(
                "hurt", 65, "EL NARRADOR",
                "Eso dolio. En el Estigia, dudar un segundo cuesta sangre.",
            ),
            "wave_clear": DialogueRule(
                "wave_clear", 90, "EL NARRADOR",
                "Silencio en la arena. El Altar Olimpico despierta con una bendicion.",
                once=False,
            ),
            "boon_zeus": DialogueRule(
                "boon_zeus", 95, "ZEUS",
                "Lleva mi trueno en cada paso, joven guerrero. Que tiemble el suelo.",
            ),
            "boon_hestia": DialogueRule(
                "boon_hestia", 95, "HESTIA",
                "Una chispa eterna para tu acero. Nada sobrevive al fuego del hogar.",
            ),
            "boon_athena": DialogueRule(
                "boon_athena", 95, "ATENA",
                "La prudencia es el escudo mas firme. Tu conjuro atravesara sus filas.",
            ),
            "dead": DialogueRule(
                "dead", 120, "EL NARRADOR",
                "El rio reclama tu sombra... pero la muerte aqui es solo el principio. Pulsa [R].",
                once=False,
            ),
        }

    def trigger(self, rule_id: str) -> None:
        rule = self._rules.get(rule_id)
        if rule is None:
            return
        if rule.once and rule.id in self.seen:
            return
        self.seen.add(rule.id)
        self.current_speaker = rule.speaker
        self.current_text = rule.text
        self.hold_frames = 220


# ---- 2. Shared Game State & Input Buffer ----


@dataclass
class GameState:
    fpg: Fpg | None = None
    floor_fpg: Fpg | None = None
    hero: Hero | None = None
    enemy_root: EnemyRoot | None = None
    altar: BoonAltar | None = None
    narrator: NarrativeDirector = field(default_factory=NarrativeDirector)
    sparks: ParticleEmitter | None = None
    fire_vfx: ParticleEmitter | None = None
    lightning_vfx: ParticleEmitter | None = None
    wave: int = 1
    boons: set[str] = field(default_factory=set)
    boon_modal_open: bool = False
    turn_mode: bool = False
    game_over: bool = False
    kills: int = 0
    sfx: dict[str, object] = field(default_factory=dict)


STATE = GameState()


def play_sfx(name: str, volume: float = 0.7, pitch: float = 1.0) -> None:
    snd = STATE.sfx.get(name)
    if snd is not None:
        play_sound(snd, volume=volume, pitch=pitch)


# ---- 3. Procedural Isometric Painted Arena Floor ----


def build_arena_floor_surface() -> Surface:
    """Load the Blender-rendered 3D isometric obsidian & lava arena background."""
    bg_file = ASSETS_DIR / "arena_bg.png"
    if bg_file.is_file():
        return Surface.from_file(bg_file)
    return Surface((WIDTH, HEIGHT), (18, 15, 28, 255))


class ArenaFloor(Process):
    def main(self):
        self.fpg = STATE.floor_fpg
        self.graph = 1
        self.x = WIDTH / 2.0
        self.y = HEIGHT / 2.0
        self.z = 500
        while True:
            yield frame()


class ArenaProp(Process):
    def __init__(self, graph: str, x: float, y: float, *, light_color: tuple[int, int, int] | None = None) -> None:
        super().__init__(x=x, y=y)
        self._prop_graph = graph
        self._light_color = light_color

    def main(self):
        self.fpg = STATE.fpg
        self.graph = self._prop_graph
        self.z = -int(self.y)
        light = None
        if self._light_color is not None:
            light = add_light_2d(self.x, self.y - 16.0, radius=105.0, color=self._light_color, intensity=0.42)
        t = random.uniform(0.0, 6.28)
        while True:
            if light is not None:
                t += 0.12
                light.radius = 100.0 + math.sin(t) * 7.0 + math.sin(t * 2.5) * 3.0
            yield frame()


class EnemyRoot(Process):
    """Parent process for all enemies & enemy projectiles (enables 1-line `S_FREEZE_TREE` Turn() pause)."""

    def __init__(self, wave_num: int = 1) -> None:
        super().__init__()
        self._wave_num = wave_num

    def main(self):
        self.visible = False
        n_sent = 1 + self._wave_num
        n_ora = max(1, self._wave_num)
        for _ in range(n_sent):
            ex = random.uniform(ARENA_LEFT + 30.0, ARENA_RIGHT - 30.0)
            ey = random.uniform(ARENA_TOP + 20.0, ARENA_TOP + 90.0)
            Sentinel(ex, ey)
        for _ in range(n_ora):
            ex = random.uniform(ARENA_LEFT + 40.0, ARENA_RIGHT - 40.0)
            ey = random.uniform(ARENA_TOP + 20.0, ARENA_BOTTOM - 80.0)
            Oracle(ex, ey)
        while True:
            yield frame()


# ---- 4. Hero Process (Input Buffer, Combo, Dash + Afterimages, Cast, Boons) ----


class Hero(Process):
    def main(self):
        self.fpg = STATE.fpg
        self.x = WIDTH * 0.5
        self.y = HEIGHT * 0.62
        self.hp = 100
        self.max_hp = 100
        self.facing_x = 1.0
        self.facing_y = 0.0
        self.iframes = 0
        self.dash_cd = 0
        self.cast_cd = 0
        self.combo_step = 0
        self.combo_reset = 0

        # 8-frame input buffer (Supergiant responsiveness!)
        buf_attack = 0
        buf_dash = 0
        buf_cast = 0

        self.play_anim("hero_idle")
        hero_light = add_light_2d(self.x, self.y - 14.0, radius=95.0, color=(120, 185, 235), intensity=0.32)
        blade_trail = TrailRenderer(
            mode="2d",
            max_points=14,
            lifetime=0.16,
            width_start=11.0,
            width_end=1.5,
            color_start=(110, 235, 255),
            color_end=(70, 100, 255),
            alpha_start=230,
            alpha_end=0,
            min_distance=3.0,
            emitting=False,
        )

        while True:
            if STATE.game_over or STATE.boon_modal_open:
                blade_trail.emitting = False
                yield frame()
                continue

            # Update cooldowns & input buffer
            if self.iframes > 0:
                self.iframes -= 1
            if self.dash_cd > 0:
                self.dash_cd -= 1
            if self.cast_cd > 0:
                self.cast_cd -= 1
            if self.combo_reset > 0:
                self.combo_reset -= 1
            else:
                self.combo_step = 0

            mp = mouse_pressed()
            if key_pressed("J") or mp[0]:
                buf_attack = 8
            elif buf_attack > 0:
                buf_attack -= 1

            if key_pressed("SPACE") or key_pressed("LSHIFT"):
                buf_dash = 8
            elif buf_dash > 0:
                buf_dash -= 1

            if key_pressed("K") or mp[2]:
                buf_cast = 8
            elif buf_cast > 0:
                buf_cast -= 1

            # Movement vector
            dx = (1.0 if (key("D") or key("RIGHT")) else 0.0) - (1.0 if (key("A") or key("LEFT")) else 0.0)
            dy = (1.0 if (key("S") or key("DOWN")) else 0.0) - (1.0 if (key("W") or key("UP")) else 0.0)
            mag = math.hypot(dx, dy)
            if mag > 1e-4:
                dx /= mag
                dy /= mag
                self.facing_x, self.facing_y = dx, dy
                self.flags = FLAG_FLIP_H if dx < -0.1 else FLAG_NONE

            # 1) DASH (highest priority, i-frames + afterimages + Zeus hook)
            if buf_dash > 0 and self.dash_cd == 0:
                buf_dash = 0
                self.dash_cd = 26
                self.iframes = 14
                STATE.narrator.trigger("first_dash")
                play_sfx("dash", volume=0.65, pitch=random.uniform(0.95, 1.08))
                ddx, ddy = (dx, dy) if mag > 1e-4 else (self.facing_x, self.facing_y)
                self.play_anim("hero_dash", restart=True)
                for step_i in range(9):
                    self.x = max(ARENA_LEFT, min(ARENA_RIGHT, self.x + ddx * 9.5))
                    self.y = max(ARENA_TOP, min(ARENA_BOTTOM, self.y + ddy * 7.2))
                    self.z = -int(self.y)
                    if hero_light is not None:
                        hero_light.x, hero_light.y = self.x, self.y - 14.0
                    if step_i % 2 == 0:
                        ghost_col = (255, 225, 90) if "zeus" in STATE.boons else (120, 210, 255)
                        self.spawn_afterimage(lifetime=0.22, color=ghost_col, alpha=170)
                    yield frame()
                # Boon Hook: Zeus Dash Lightning AoE
                if "zeus" in STATE.boons:
                    add_telegraph("circle", self.x, self.y, radius=56.0, duration=0.18, progress=1.0, color=(255, 230, 80), fill_alpha=95)
                    if STATE.lightning_vfx is not None:
                        STATE.lightning_vfx.emit(16, x=self.x, y=self.y - 8.0)
                    camera_shake(3.0, 6)
                    self._damage_enemies_in_radius(self.x, self.y, 60.0, 22, knockback=5.0)
                continue

            # 2) ARCANE CAST (K / Right Click)
            if buf_cast > 0 and self.cast_cd == 0:
                buf_cast = 0
                self.cast_cd = 32
                play_sfx("cast", volume=0.7)
                mx, my = mouse_pos()
                ax, ay = mx - self.x, my - self.y
                am = math.hypot(ax, ay)
                if am > 4.0:
                    ax, ay = ax / am, ay / am
                else:
                    ax, ay = self.facing_x, self.facing_y
                CastOrb(self.x, self.y - 10.0, ax, ay, pierce=("athena" in STATE.boons))
                yield frame()
                continue

            # 3) 3-HIT SWORD COMBO with AnimationClip frame events & Dash-Cancel window
            if buf_attack > 0:
                buf_attack = 0
                self.combo_step = (self.combo_step % 3) + 1
                self.combo_reset = 36
                play_sfx("slash", volume=0.7, pitch=0.92 + self.combo_step * 0.1)
                self.play_anim("hero_attack", restart=True, speed=1.15)
                blade_trail.clear()
                blade_trail.color_start = (255, 130, 50) if "hestia" in STATE.boons else (110, 235, 255)
                blade_trail.emitting = True

                atk_ang = math.atan2(self.facing_y, self.facing_x)
                for f_idx in range(12):
                    # Dash-cancel allowed during recovery (f_idx >= 7)
                    if f_idx >= 7 and (key_pressed("SPACE") or key_pressed("LSHIFT")):
                        buf_dash = 8
                        break
                    # Lunge slightly forward
                    if f_idx < 5:
                        self.x = max(ARENA_LEFT, min(ARENA_RIGHT, self.x + math.cos(atk_ang) * 2.6))
                        self.y = max(ARENA_TOP, min(ARENA_BOTTOM, self.y + math.sin(atk_ang) * 2.0))
                    self.z = -int(self.y)
                    if hero_light is not None:
                        hero_light.x, hero_light.y = self.x, self.y - 14.0

                    # Arc trail sample around blade swing
                    sweep = atk_ang + (-1.1 + (f_idx / 11.0) * 2.2) * (1.0 if self.combo_step != 2 else -1.0)
                    blade_trail.add_point(self.x + math.cos(sweep) * 34.0, self.y - 12.0 + math.sin(sweep) * 24.0, force=True)

                    events = self.step_anim()
                    if "hitbox_on" in events:
                        dmg = 24 + (8 if self.combo_step == 3 else 0)
                        if "hestia" in STATE.boons:
                            dmg = int(dmg * 1.35)
                        hit_x = self.x + math.cos(atk_ang) * 26.0
                        hit_y = self.y + math.sin(atk_ang) * 20.0
                        hits = self._damage_enemies_in_radius(hit_x, hit_y, 44.0, dmg, knockback=7.5 if self.combo_step == 3 else 4.0)
                        if hits > 0:
                            hit_stop(4 if self.combo_step == 3 else 2)
                            camera_shake(5.5 if self.combo_step == 3 else 2.8, 8)
                            play_sfx("hit", volume=0.8, pitch=random.uniform(0.9, 1.1))
                            if STATE.sparks is not None:
                                STATE.sparks.emit(14, x=hit_x, y=hit_y - 10.0)
                            if "hestia" in STATE.boons and STATE.fire_vfx is not None:
                                STATE.fire_vfx.emit(12, x=hit_x, y=hit_y - 10.0)
                    yield frame()

                blade_trail.emitting = False
                continue

            # 4) NORMAL MOVEMENT
            if mag > 1e-4:
                self.x = max(ARENA_LEFT, min(ARENA_RIGHT, self.x + dx * 3.1))
                self.y = max(ARENA_TOP, min(ARENA_BOTTOM, self.y + dy * 2.4))
                self.play_anim("hero_run")
            else:
                self.play_anim("hero_idle")

            self.step_anim()
            self.z = -int(self.y)
            if hero_light is not None:
                hero_light.x, hero_light.y = self.x, self.y - 14.0
            yield frame()

    def _damage_enemies_in_radius(self, cx: float, cy: float, radius: float, dmg: int, knockback: float = 4.0) -> int:
        rt = get_runtime()
        if rt is None:
            return 0
        hits = 0
        for p in list(rt.scheduler.processes):
            if isinstance(p, (Sentinel, Oracle)) and p.hp > 0:
                dist = math.hypot(p.x - cx, p.y - cy)
                if dist <= radius:
                    p.take_damage(dmg, cx, cy, knockback=knockback, burn=("hestia" in STATE.boons))
                    hits += 1
        return hits

    def take_damage(self, amount: int) -> None:
        if self.iframes > 0 or STATE.game_over or STATE.boon_modal_open:
            return
        eff = int(amount * 0.7) if "athena" in STATE.boons else amount
        self.hp = max(0, self.hp - max(1, eff))
        self.iframes = 32
        self.flash(8, (255, 70, 70))
        camera_shake(6.0, 10)
        hit_stop(3)
        play_sfx("hit", volume=0.85, pitch=0.72)
        STATE.narrator.trigger("hurt")
        if self.hp <= 0:
            STATE.game_over = True
            STATE.narrator.trigger("dead")
            set_music_mix({"base": 0.6, "combat": 0.0, "boon": 0.3}, fade_seconds=0.8)


class CastOrb(Process):
    def __init__(self, x: float, y: float, dx: float, dy: float, *, pierce: bool = False) -> None:
        super().__init__(x=x, y=y)
        self.dx = dx
        self.dy = dy
        self.pierce = pierce

    def main(self):
        self.fpg = STATE.fpg
        self.graph = "fx_cast_orb"
        self.z = -int(self.y) - 10
        trail = TrailRenderer(
            mode="2d",
            max_points=12,
            lifetime=0.18,
            width_start=7.0,
            width_end=1.0,
            color_start=(80, 240, 255),
            color_end=(60, 80, 240),
        )
        trail.attach(self)
        hit_ids: set[int] = set()

        for _ in range(55):
            self.x += self.dx * 7.2
            self.y += self.dy * 6.0
            self.z = -int(self.y) - 10
            if not (ARENA_LEFT - 12 <= self.x <= ARENA_RIGHT + 12 and ARENA_TOP - 12 <= self.y <= ARENA_BOTTOM + 12):
                break
            rt = get_runtime()
            if rt is not None:
                for p in list(rt.scheduler.processes):
                    if isinstance(p, (Sentinel, Oracle)) and p.hp > 0 and p.id not in hit_ids:
                        if math.hypot(p.x - self.x, p.y - self.y) <= 24.0:
                            hit_ids.add(p.id)
                            p.take_damage(20, self.x, self.y, knockback=3.0)
                            if STATE.sparks is not None:
                                STATE.sparks.emit(10, x=self.x, y=self.y)
                            play_sfx("hit", volume=0.6, pitch=1.25)
                            if not self.pierce:
                                trail.emitting = False
                                return
            yield frame()
        trail.emitting = False


# ---- 5. Enemies with Ground Telegraphs ----


class Sentinel(Process):
    """Heavy melee enemy that approaches and telegraphs a cone cleave on the ground."""

    def __init__(self, x: float, y: float) -> None:
        super().__init__(x=x, y=y)
        self.hp = 65 + STATE.wave * 15
        self.burn_ticks = 0

    def take_damage(self, dmg: int, src_x: float, src_y: float, *, knockback: float = 4.0, burn: bool = False) -> None:
        self.hp -= dmg
        self.flash(6, (255, 255, 255))
        if burn:
            self.burn_ticks = 3
        ang = math.atan2(self.y - src_y, self.x - src_x)
        self.x = max(ARENA_LEFT, min(ARENA_RIGHT, self.x + math.cos(ang) * knockback))
        self.y = max(ARENA_TOP, min(ARENA_BOTTOM, self.y + math.sin(ang) * knockback * 0.75))
        if self.hp <= 0:
            STATE.kills += 1
            STATE.narrator.trigger("first_kill")
            if STATE.sparks is not None:
                STATE.sparks.emit(18, x=self.x, y=self.y - 12.0)
            signal(self, S_KILL)

    def main(self):
        self.fpg = STATE.fpg
        self.play_anim("sentinel_idle")
        burn_timer = 0
        while self.hp > 0:
            hero = STATE.hero
            if hero is None or STATE.game_over or STATE.boon_modal_open:
                yield frame()
                continue

            if self.burn_ticks > 0:
                burn_timer += 1
                if burn_timer >= 30:
                    burn_timer = 0
                    self.burn_ticks -= 1
                    if STATE.fire_vfx is not None:
                        STATE.fire_vfx.emit(6, x=self.x, y=self.y - 10.0)
                    self.take_damage(6, self.x, self.y, knockback=0.0)
                    if self.hp <= 0:
                        return

            dx, dy = hero.x - self.x, hero.y - self.y
            dist = math.hypot(dx, dy)
            self.flags = FLAG_FLIP_H if dx < -2.0 else FLAG_NONE

            if dist > 48.0:
                self.x += (dx / max(1.0, dist)) * 1.35
                self.y += (dy / max(1.0, dist)) * 1.05
                self.z = -int(self.y)
                yield frame()
            else:
                # Windup + Ground Cone Telegraph (0.65s)
                ang_deg = math.degrees(math.atan2(dy, dx))
                self.graph = "sentinel_windup"
                play_sfx("telegraph", volume=0.45)
                add_telegraph(
                    "cone",
                    self.x,
                    self.y,
                    radius=58.0,
                    angle=ang_deg,
                    arc_deg=78.0,
                    duration=0.65,
                    color=(255, 70, 45),
                )
                for _ in range(39):
                    self.z = -int(self.y)
                    yield frame()
                # Strike!
                self.graph = "sentinel_strike"
                play_sfx("slash", volume=0.55, pitch=0.68)
                hdx, hdy = hero.x - self.x, hero.y - self.y
                hdist = math.hypot(hdx, hdy)
                if hdist <= 60.0:
                    hang = math.degrees(math.atan2(hdy, hdx))
                    diff = abs((hang - ang_deg + 180.0) % 360.0 - 180.0)
                    if diff <= 42.0:
                        hero.take_damage(18)
                for _ in range(22):
                    yield frame()
                self.graph = "sentinel_idle"


class Oracle(Process):
    """Floating ranged caster that summons ground circle telegraphs and arcane orbs."""

    def __init__(self, x: float, y: float) -> None:
        super().__init__(x=x, y=y)
        self.hp = 48 + STATE.wave * 10
        self.burn_ticks = 0

    def take_damage(self, dmg: int, src_x: float, src_y: float, *, knockback: float = 4.0, burn: bool = False) -> None:
        self.hp -= dmg
        self.flash(6, (255, 255, 255))
        if burn:
            self.burn_ticks = 3
        ang = math.atan2(self.y - src_y, self.x - src_x)
        self.x = max(ARENA_LEFT, min(ARENA_RIGHT, self.x + math.cos(ang) * knockback))
        self.y = max(ARENA_TOP, min(ARENA_BOTTOM, self.y + math.sin(ang) * knockback * 0.75))
        if self.hp <= 0:
            STATE.kills += 1
            STATE.narrator.trigger("first_kill")
            if STATE.sparks is not None:
                STATE.sparks.emit(16, x=self.x, y=self.y - 12.0)
            signal(self, S_KILL)

    def main(self):
        self.fpg = STATE.fpg
        self.graph = "oracle_idle"
        cooldown = random.randint(45, 90)
        burn_timer = 0
        while self.hp > 0:
            hero = STATE.hero
            if hero is None or STATE.game_over or STATE.boon_modal_open:
                yield frame()
                continue

            if self.burn_ticks > 0:
                burn_timer += 1
                if burn_timer >= 30:
                    burn_timer = 0
                    self.burn_ticks -= 1
                    self.take_damage(6, self.x, self.y, knockback=0.0)
                    if self.hp <= 0:
                        return

            dx, dy = hero.x - self.x, hero.y - self.y
            dist = math.hypot(dx, dy)
            self.flags = FLAG_FLIP_H if dx < -2.0 else FLAG_NONE
            if dist < 110.0:
                self.x = max(ARENA_LEFT, min(ARENA_RIGHT, self.x - (dx / max(1.0, dist)) * 1.1))
                self.y = max(ARENA_TOP, min(ARENA_BOTTOM, self.y - (dy / max(1.0, dist)) * 0.9))
            self.z = -int(self.y)

            cooldown -= 1
            if cooldown <= 0:
                cooldown = 125
                self.graph = "oracle_cast"
                tx, ty = hero.x, hero.y
                play_sfx("telegraph", volume=0.5, pitch=1.2)
                add_telegraph("circle", tx, ty, radius=38.0, duration=0.85, color=(215, 70, 255))
                for _ in range(51):
                    yield frame()
                # Detonate telegraphed arcane blast
                if STATE.sparks is not None:
                    STATE.sparks.emit(14, x=tx, y=ty)
                if math.hypot(hero.x - tx, hero.y - ty) <= 38.0:
                    hero.take_damage(15)
                # Also fire an EnemyOrb
                odx, ody = hero.x - self.x, hero.y - self.y
                om = max(1.0, math.hypot(odx, ody))
                EnemyOrb(self.x, self.y - 12.0, odx / om, ody / om)
                for _ in range(18):
                    yield frame()
                self.graph = "oracle_idle"
            yield frame()


class EnemyOrb(Process):
    def __init__(self, x: float, y: float, dx: float, dy: float) -> None:
        super().__init__(x=x, y=y)
        self.dx = dx
        self.dy = dy

    def main(self):
        self.fpg = STATE.fpg
        self.graph = "fx_enemy_orb"
        for _ in range(110):
            self.x += self.dx * 3.2
            self.y += self.dy * 2.6
            self.z = -int(self.y) - 10
            if STATE.hero is not None and math.hypot(STATE.hero.x - self.x, STATE.hero.y - self.y) <= 18.0:
                STATE.hero.take_damage(12)
                return
            if not (ARENA_LEFT - 10 <= self.x <= ARENA_RIGHT + 10 and ARENA_TOP - 10 <= self.y <= ARENA_BOTTOM + 10):
                return
            yield frame()


# ---- 6. Boon Altar & Wave Director ----


class BoonAltar(Process):
    def main(self):
        self.fpg = STATE.fpg
        self.graph = "prop_altar"
        self.x = WIDTH * 0.5
        self.y = HEIGHT * 0.46
        self.z = -int(self.y)
        light = add_light_2d(self.x, self.y - 16.0, radius=110.0, color=(235, 170, 55), intensity=0.45)
        t = 0.0
        while True:
            t += 0.08
            if light is not None:
                light.radius = 105.0 + math.sin(t) * 10.0
            if STATE.hero is not None and not STATE.boon_modal_open:
                if math.hypot(STATE.hero.x - self.x, STATE.hero.y - self.y) <= 44.0:
                    STATE.boon_modal_open = True
                    set_music_mix({"base": 0.45, "combat": 0.0, "boon": 1.0}, fade_seconds=0.6)
            yield frame()


class ArenaDirector(Process):
    """Spawns waves under `EnemyRoot`, manages Turn() tactical freeze, and opens the Boon Altar."""

    def main(self):
        self._wave_grace = 0
        STATE.narrator.trigger("intro")
        self._spawn_wave(STATE.wave)

        while True:
            if self._wave_grace > 0:
                self._wave_grace -= 1
            if key_pressed("ESCAPE"):
                exit_game()
                return

            if key_pressed("R") and STATE.game_over:
                self._restart()

            # Transistor-style Turn() tactical pause via S_FREEZE_TREE / S_WAKEUP_TREE!
            if key_pressed("TAB") and not STATE.boon_modal_open and not STATE.game_over:
                STATE.turn_mode = not STATE.turn_mode
                if STATE.enemy_root is not None:
                    if STATE.turn_mode:
                        signal(STATE.enemy_root, S_FREEZE_TREE)
                        set_music_mix({"base": 0.4, "combat": 0.0, "boon": 0.9}, fade_seconds=0.35)
                        STATE.narrator.trigger("turn_mode")
                    else:
                        signal(STATE.enemy_root, S_WAKEUP_TREE)
                        set_music_mix({"base": 0.85, "combat": 1.0, "boon": 0.0}, fade_seconds=0.35)

            # Boon selection keyboard shortcuts (1 / 2 / 3)
            if STATE.boon_modal_open:
                if key_pressed("1"):
                    self.choose_boon("zeus")
                elif key_pressed("2"):
                    self.choose_boon("hestia")
                elif key_pressed("3"):
                    self.choose_boon("athena")

            # Check wave completion
            if self._wave_grace == 0 and not STATE.game_over and STATE.altar is None and not STATE.boon_modal_open:
                if self._alive_enemies() == 0:
                    STATE.narrator.trigger("wave_clear")
                    set_music_mix({"base": 0.6, "combat": 0.0, "boon": 0.75}, fade_seconds=0.7)
                    STATE.altar = BoonAltar()

            yield frame()

    def _alive_enemies(self) -> int:
        rt = get_runtime()
        if rt is None:
            return 0
        return sum(1 for p in rt.scheduler.processes if isinstance(p, (Sentinel, Oracle)))

    def _spawn_wave(self, wave_num: int) -> None:
        if STATE.enemy_root is not None:
            signal(STATE.enemy_root, S_KILL_TREE)
        STATE.turn_mode = False
        self._wave_grace = 6
        set_music_mix({"base": 0.85, "combat": 1.0, "boon": 0.0}, fade_seconds=0.6)
        STATE.enemy_root = EnemyRoot(wave_num)

    def choose_boon(self, boon_id: str) -> None:
        if not STATE.boon_modal_open:
            return
        STATE.boons.add(boon_id)
        if boon_id == "athena" and STATE.hero is not None:
            STATE.hero.hp = min(STATE.hero.max_hp, STATE.hero.hp + 25)
        STATE.boon_modal_open = False
        play_sfx("boon_pick", volume=0.85)
        STATE.narrator.trigger(f"boon_{boon_id}")
        if STATE.altar is not None:
            signal(STATE.altar, S_KILL)
            STATE.altar = None
        STATE.wave += 1
        self._spawn_wave(STATE.wave)

    def _restart(self) -> None:
        STATE.game_over = False
        STATE.wave = 1
        STATE.boons.clear()
        STATE.boon_modal_open = False
        if STATE.altar is not None:
            signal(STATE.altar, S_KILL)
            STATE.altar = None
        if STATE.hero is not None:
            STATE.hero.hp = STATE.hero.max_hp
            STATE.hero.x = WIDTH * 0.5
            STATE.hero.y = HEIGHT * 0.62
        self._spawn_wave(1)


# ---- 7. Declarative `.dui` HUD Process ----


class HudUI(UIProcess):
    def __init__(self, director: ArenaDirector) -> None:
        super().__init__()
        self._director = director
        self.wave_text = "OLEADA 1"
        self.hp_text = "VIDA: 100 / 100"
        self.boons_text = "Bendiciones: Ninguna"
        self.turn_text = ""
        self.narrator_speaker = "EL NARRADOR"
        self.narrator_text = ""

    def main(self):
        self.load_ui(UI_PATH, z=-2000, coordinate_space="window")
        if self.ui is not None:
            self.ui.bind(self)
            for bid, elem_id in (("zeus", "#boon-zeus"), ("hestia", "#boon-hestia"), ("athena", "#boon-athena")):
                btn = self.ui.query(elem_id)
                if btn is not None:
                    btn.on("click", lambda _ev, b=bid: self._director.choose_boon(b))

        while True:
            self.wave_text = f"OLEADA {STATE.wave}  |  BAJAS: {STATE.kills}"
            if STATE.hero is not None:
                self.hp_text = f"VIDA: {STATE.hero.hp} / {STATE.hero.max_hp}"
            self.boons_text = "Bendiciones: " + (", ".join(sorted(b.upper() for b in STATE.boons)) or "Ninguna")
            self.turn_text = "MODO TURN() ACTIVO" if STATE.turn_mode else ""
            self.narrator_speaker = STATE.narrator.current_speaker
            self.narrator_text = STATE.narrator.current_text

            if self.ui is not None:
                modal = self.ui.query("#boon-modal")
                if modal is not None:
                    modal.toggle_class("hidden", not STATE.boon_modal_open)
                badge = self.ui.query("#turn-badge")
                if badge is not None:
                    badge.toggle_class("hidden", not STATE.turn_mode)
            yield frame()


# ---- 8. Entrypoint ----


def setup() -> None:
    set_clear_color(10, 9, 16)
    clear_lights_2d()
    clear_effects()

    # Balanced moody underworld lighting (no white clipping) + subtle bloom & vignette
    set_ambient_2d((138, 130, 152))
    add_effect("bloom", intensity=0.14, threshold=0.84)
    add_effect("vignette", intensity=0.35)

    # Load Blender-baked isometric FPG & procedural floor
    STATE.fpg = load_fpg(ASSETS_DIR / "styx_sprites.dfpg")
    STATE.floor_fpg = create_fpg("arena_floor")
    STATE.floor_fpg.add_surface(1, build_arena_floor_surface(), alias="floor")

    # Load SFX & start 3-stem adaptive soundtrack
    for name in ("slash", "dash", "hit", "cast", "boon_pick", "telegraph"):
        STATE.sfx[name] = load_sound(SFX_DIR / f"{name}.wav")

    play_music_stems(
        {
            "base": MUSIC_DIR / "base.wav",
            "combat": MUSIC_DIR / "combat.wav",
            "boon": MUSIC_DIR / "boon.wav",
        },
        volumes={"base": 0.85, "combat": 1.0, "boon": 0.0},
    )

    # Pooled VFX emitters
    STATE.sparks = ParticleEmitter(
        mode="2d", max_particles=96, speed=(1.5, 4.8), spread=360.0,
        lifetime=(0.18, 0.42), size_start=4.0, size_end=1.0,
        color_start=(255, 240, 180), color_end=(255, 90, 40),
    )
    STATE.fire_vfx = ParticleEmitter(
        mode="2d", max_particles=72, speed=(0.8, 2.6), spread=120.0, angle=90.0,
        lifetime=(0.25, 0.55), size_start=5.0, size_end=1.0,
        color_start=(255, 190, 60), color_end=(220, 40, 20),
    )
    STATE.lightning_vfx = ParticleEmitter(
        mode="2d", max_particles=72, speed=(2.5, 6.0), spread=360.0,
        lifetime=(0.12, 0.28), size_start=4.5, size_end=1.0,
        color_start=(255, 255, 190), color_end=(120, 210, 255),
    )

    # Arena floor & corner props (Blender-baked pillars & flickering braziers)
    ArenaFloor()
    for px, py in ((114, 72), (WIDTH - 114, 72), (114, HEIGHT - 70), (WIDTH - 114, HEIGHT - 70)):
        ArenaProp("prop_brazier", px, py, light_color=(240, 125, 45))
    ArenaProp("prop_pillar", 184, 96)
    ArenaProp("prop_pillar", WIDTH - 184, 96)

    STATE.hero = Hero()
    director = ArenaDirector()
    HudUI(director)


def main() -> None:
    try:
        run(setup=setup)
    finally:
        stop_music_stems()


if __name__ == "__main__":
    main()
