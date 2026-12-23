"""Divyr UI Toolkit Demo — Full Phase 1 + Phase 2 + Phase 3 Showcase.

Showcases:
- High-res 16:9 logical canvas (640x360 scaled 2x -> 1280x720) + optional HD "window" overlay
- Flexbox layout, px/%/vw/vh units, CSS variables, :hover/:active/:focus, ::fill, ::thumb
- Smooth CSS transitions (`transition: background-color 150ms ease-out, ...`)
- FPG icons + 9-slice panel background (`fpg("ui_sprites", "panel_9slice")`)
- Phase 3 widgets: `<input type="text">`, `<slider min="20" max="200" step="10">`, `<scroll>`
- Explicit spatial keyboard/gamepad focus nav (`nav-up`, `nav-down`, `nav-left`, `nav-right`)
- Reactive data binding (`self.ui.bind(STATE)`) with format specs (`{{ score:06d }}`)
- Dual event ergonomics: callbacks (`.on("click"|"change"|"submit", ...)`) + polled `clicked()`
- Pointer gating: clicking arena orbs works while clicking UI widgets is consumed by UI
- Classic DIV signals (`S_FREEZE_TREE` / `S_WAKEUP_TREE`) integrated with `UIProcess`
"""

from __future__ import annotations

import math
import random
from dataclasses import dataclass

import divyr


@dataclass
class DemoState:
    hp: int = 80
    max_hp: int = 100
    lives: int = 3
    score: int = 0
    player_name: str = "NOVA-7"
    speed_pct: int = 100
    difficulty: str = "Normal"
    mode_label: str = "CLICK ORBS • ESC SETTINGS"
    paused: bool = False
    log_0: str = "• Arena ready (640x360 logical)"
    log_1: str = "• Click cyan orbs to score +100"
    log_2: str = "• Wheel scrolls this <scroll> box"
    log_3: str = "• Press ESC for <input> & <slider>"
    log_4: str = "• Arrow keys / D-pad move focus"
    log_5: str = "• HD Badge tests window-space UI"
    log_6: str = "• 9-slice panel uses ui_sprites.dfpg"
    log_7: str = "• Save .dui/.dcss in IDE to hot-reload"

    def push_log(self, entry: str) -> None:
        lines = [
            f"• {entry}",
            self.log_0,
            self.log_1,
            self.log_2,
            self.log_3,
            self.log_4,
            self.log_5,
            self.log_6,
        ]
        for idx, text in enumerate(lines):
            setattr(self, f"log_{idx}", text)


STATE = DemoState()
DIFFICULTIES = ("Casual", "Normal", "Arcade")
FPG_UI: divyr.Fpg | None = None


class SparkParticle(divyr.Process):
    def __init__(self, x: float, y: float, vx: float, vy: float) -> None:
        super().__init__()
        self.x = x
        self.y = y
        self.vx = vx
        self.vy = vy
        self.z = -10
        self.fpg = FPG_UI
        self.graph = "spark"

    def main(self):
        for step in range(18):
            self.x += self.vx
            self.y += self.vy
            self.vx *= 0.92
            self.vy *= 0.92
            self.alpha = max(0, int(255 * (1.0 - step / 18.0)))
            self.size = 100.0 * (1.0 - step / 24.0)
            yield divyr.frame()


class EnergyOrb(divyr.Process):
    """Floating collectible orb inside the logical 640x360 arena."""

    def __init__(self, x: float, y: float, speed_scale: float = 1.0) -> None:
        super().__init__()
        self.x = x
        self.y = y
        angle = random.uniform(0.0, math.tau)
        speed = random.uniform(1.1, 2.2) * speed_scale
        self.vx = math.cos(angle) * speed
        self.vy = math.sin(angle) * speed
        self.z = 0
        self.fpg = FPG_UI
        self.graph = "orb"
        self.phase = random.uniform(0.0, math.tau)

    def main(self):
        while True:
            self.phase += 0.08
            speed_mult = max(0.2, STATE.speed_pct / 100.0)
            self.x += self.vx * speed_mult
            self.y += self.vy * speed_mult
            self.size = 95.0 + math.sin(self.phase) * 10.0

            # Keep inside playfield between top HUD and bottom dock
            if self.x < 24 or self.x > 616:
                self.vx = -self.vx
                self.x = max(24.0, min(616.0, self.x))
            if self.y < 64 or self.y > 292:
                self.vy = -self.vy
                self.y = max(64.0, min(292.0, self.y))

            # Click-to-collect (automatically gated when UI consumes mouse!)
            if divyr.mouse_pressed()[0]:
                mx, my = divyr.mouse_pos()
                if (mx - self.x) ** 2 + (my - self.y) ** 2 <= 22.0**2:
                    STATE.score += 100
                    STATE.push_log(f"Collected orb! Score={STATE.score}")
                    for i in range(6):
                        a = (math.tau / 6.0) * i
                        SparkParticle(self.x, self.y, math.cos(a) * 2.4, math.sin(a) * 2.4)
                    self.x = random.uniform(220.0, 580.0)
                    self.y = random.uniform(80.0, 270.0)

            yield divyr.frame()


class WorldRoot(divyr.Process):
    """Parent process for arena entities so S_FREEZE_TREE pauses gameplay cleanly."""

    def __init__(self) -> None:
        super().__init__()
        self.z = 100

    def spawn_orb(self) -> None:
        mult = {"Casual": 0.75, "Normal": 1.0, "Arcade": 1.45}.get(STATE.difficulty, 1.0)
        EnergyOrb(random.uniform(220.0, 570.0), random.uniform(85.0, 265.0), speed_scale=mult)

    def main(self):
        for _ in range(7):
            self.spawn_orb()
        while True:
            yield divyr.frame()


class HudController(divyr.UIProcess):
    """Controls the logical HUD/Settings modal and window-space HD banner."""

    def __init__(self, world: WorldRoot) -> None:
        super().__init__()
        self.world = world
        self.hd_banner: divyr.UIDocument | None = None

    def on_kill(self) -> None:
        if self.hd_banner is not None:
            divyr.unload_ui(self.hd_banner)
            self.hd_banner = None
        super().on_kill()

    def _sync_hp_style(self) -> None:
        bar = self.ui.query("#hp-bar")
        if bar is not None:
            bar.toggle_class("low", STATE.hp <= 30)

    def _set_paused(self, paused: bool) -> None:
        STATE.paused = paused
        STATE.mode_label = "PAUSED" if paused else "CLICK ORBS • ESC SETTINGS"
        divyr.signal(
            self.world,
            divyr.S_FREEZE_TREE if paused else divyr.S_WAKEUP_TREE,
        )
        overlay = self.ui.query("#pause-overlay")
        if overlay is not None:
            overlay.toggle_class("hidden", not paused)

    def main(self):
        self.load_ui("assets/ui/hud.dui", z=-500, coordinate_space="logical")
        self.ui.bind(STATE)
        self._sync_hp_style()

        # Secondary crisp HD window-space overlay badge
        self.hd_banner = divyr.load_ui(
            "assets/ui/hd_banner.dui",
            z=-2000,
            visible=True,
            coordinate_space="window",
        )
        self.hd_banner.bind(STATE)

        # Callback-style event handlers
        btn_heal = self.ui.query("#btn-heal")
        if btn_heal is not None:
            def on_heal(_ev) -> None:
                STATE.hp = min(STATE.max_hp, STATE.hp + 20)
                STATE.push_log(f"Healed +20 HP ({STATE.hp}/{STATE.max_hp})")
                self._sync_hp_style()

            btn_heal.on("click", on_heal)

        btn_damage = self.ui.query("#btn-damage")
        if btn_damage is not None:
            def on_damage(_ev) -> None:
                STATE.hp = max(0, STATE.hp - 20)
                if STATE.hp == 0 and STATE.lives > 0:
                    STATE.lives -= 1
                    STATE.hp = STATE.max_hp
                    STATE.push_log(f"Life lost! Remaining: x{STATE.lives}")
                else:
                    STATE.push_log(f"Damage -20 HP ({STATE.hp}/{STATE.max_hp})")
                self._sync_hp_style()

            btn_damage.on("click", on_damage)

        btn_diff = self.ui.query("#btn-difficulty")
        if btn_diff is not None:
            def on_difficulty(_ev) -> None:
                idx = (DIFFICULTIES.index(STATE.difficulty) + 1) % len(DIFFICULTIES)
                STATE.difficulty = DIFFICULTIES[idx]
                STATE.push_log(f"Difficulty -> {STATE.difficulty}")

            btn_diff.on("click", on_difficulty)

        # Phase 3 <input> handler
        input_name = self.ui.query("#input-name")
        if input_name is not None:
            def on_name_change(ev) -> None:
                val = str(getattr(ev.target, "value", "") or "").strip()
                STATE.player_name = val or "PILOT"

            def on_name_submit(ev) -> None:
                on_name_change(ev)
                STATE.push_log(f"Pilot renamed: {STATE.player_name}")

            input_name.on("change", on_name_change)
            input_name.on("submit", on_name_submit)

        # Phase 3 <slider> handler
        slider_speed = self.ui.query("#slider-speed")
        if slider_speed is not None:
            def on_speed_change(ev) -> None:
                try:
                    STATE.speed_pct = int(round(float(getattr(ev.target, "value", 100))))
                    STATE.push_log(f"Orb speed -> {STATE.speed_pct}%")
                except (TypeError, ValueError):
                    pass

            slider_speed.on("change", on_speed_change)

        # Polled DIV-style loop
        while True:
            if divyr.key_pressed("esc", ignore_ui=True) or self.ui.clicked("#btn-pause"):
                self._set_paused(not STATE.paused)

            if self.ui.clicked("#btn-resume"):
                self._set_paused(False)

            if self.ui.clicked("#btn-spawn"):
                self.world.spawn_orb()
                STATE.score += 10
                STATE.push_log("Spawned new energy orb (+10)")

            if self.ui.clicked("#btn-hd-toggle") and self.hd_banner is not None:
                self.hd_banner.visible = not self.hd_banner.visible
                STATE.push_log(
                    f"HD window badge: {'ON' if self.hd_banner.visible else 'OFF'}"
                )

            if self.ui.clicked("#btn-reset"):
                STATE.hp = 80
                STATE.lives = 3
                STATE.score = 0
                STATE.player_name = "NOVA-7"
                STATE.speed_pct = 100
                STATE.difficulty = "Normal"
                if input_name is not None:
                    input_name.value = STATE.player_name
                if slider_speed is not None:
                    slider_speed.value = 100
                STATE.push_log("Demo state reset")
                self._sync_hp_style()
                self._set_paused(False)

            if self.ui.clicked("#btn-quit"):
                divyr.exit_game()

            yield divyr.frame()


def setup() -> None:
    global FPG_UI
    FPG_UI = divyr.load_fpg("assets/ui_sprites.dfpg")
    world = WorldRoot()
    HudController(world)


if __name__ == "__main__":
    divyr.run(setup, clear_color=(13, 16, 23))
