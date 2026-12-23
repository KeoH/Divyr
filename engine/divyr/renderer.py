"""Backend-agnostic Renderer facade, LRU TransformCache, and canonical InputState.

Z-Order Convention (Classic DIV 2D):
    Higher `z` values are drawn FURTHER BACK (first).
    Lower `z` values are drawn IN FRONT (last, on top of higher `z`).
    For example, a background at `z=100` is drawn behind a player at `z=0`,
    which is drawn behind a HUD element at `z=-100`.
"""

from __future__ import annotations

import math
from collections import OrderedDict
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any

from .backends.base import AlphaMask, EngineBackend, Rect, Surface
from .process import FLAG_FLIP_H, FLAG_FLIP_V, Process

if TYPE_CHECKING:
    from .collision3d import CollisionSystem3D
    from .fpg import SpriteEntry
    from .scene3d import Scene3D
    from .scroll import ScrollManager
    from .text import TextManager
    from .ui.manager import UIManager

# Canonical Raylib-compatible integer key codes
KEY_SPACE = 32
KEY_APOSTROPHE = 39
KEY_COMMA = 44
KEY_MINUS = 45
KEY_PERIOD = 46
KEY_SLASH = 47
KEY_SEMICOLON = 59
KEY_EQUAL = 61
KEY_LEFT_BRACKET = 91
KEY_BACKSLASH = 92
KEY_RIGHT_BRACKET = 93
KEY_GRAVE = 96

KEY_ESCAPE = 256
KEY_ENTER = 257
KEY_TAB = 258
KEY_BACKSPACE = 259
KEY_INSERT = 260
KEY_DELETE = 261
KEY_RIGHT = 262
KEY_LEFT = 263
KEY_DOWN = 264
KEY_UP = 265
KEY_PAGE_UP = 266
KEY_PAGE_DOWN = 267
KEY_HOME = 268
KEY_END = 269
KEY_CAPS_LOCK = 280
KEY_F1 = 290
KEY_F2 = 291
KEY_F3 = 292
KEY_F4 = 293
KEY_F5 = 294
KEY_F6 = 295
KEY_F7 = 296
KEY_F8 = 297
KEY_F9 = 298
KEY_F10 = 299
KEY_F11 = 300
KEY_F12 = 301
KEY_LEFT_SHIFT = 340
KEY_LEFT_CONTROL = 341
KEY_LEFT_ALT = 342
KEY_RIGHT_SHIFT = 344
KEY_RIGHT_CONTROL = 345
KEY_RIGHT_ALT = 346

_KEY_ALIASES: dict[str, int] = {
    "left": KEY_LEFT,
    "right": KEY_RIGHT,
    "up": KEY_UP,
    "down": KEY_DOWN,
    "space": KEY_SPACE,
    "enter": KEY_ENTER,
    "return": KEY_ENTER,
    "esc": KEY_ESCAPE,
    "escape": KEY_ESCAPE,
    "tab": KEY_TAB,
    "backspace": KEY_BACKSPACE,
    "insert": KEY_INSERT,
    "delete": KEY_DELETE,
    "home": KEY_HOME,
    "end": KEY_END,
    "pageup": KEY_PAGE_UP,
    "pagedown": KEY_PAGE_DOWN,
    "lshift": KEY_LEFT_SHIFT,
    "rshift": KEY_RIGHT_SHIFT,
    "shift": KEY_LEFT_SHIFT,
    "lctrl": KEY_LEFT_CONTROL,
    "rctrl": KEY_RIGHT_CONTROL,
    "ctrl": KEY_LEFT_CONTROL,
    "lalt": KEY_LEFT_ALT,
    "ralt": KEY_RIGHT_ALT,
    "alt": KEY_LEFT_ALT,
    "minus": KEY_MINUS,
    "equals": KEY_EQUAL,
    "equal": KEY_EQUAL,
    "comma": KEY_COMMA,
    "period": KEY_PERIOD,
    "slash": KEY_SLASH,
    "semicolon": KEY_SEMICOLON,
    "apostrophe": KEY_APOSTROPHE,
    "grave": KEY_GRAVE,
}

# Populate A-Z (65-90), 0-9 (48-57), F1-F12 (290-301)
for _c in range(ord("a"), ord("z") + 1):
    _KEY_ALIASES[chr(_c)] = ord(chr(_c).upper())
for _d in range(10):
    _KEY_ALIASES[str(_d)] = ord("0") + _d
for _fn in range(1, 13):
    _KEY_ALIASES[f"f{_fn}"] = KEY_F1 + (_fn - 1)

ALL_TRACKED_KEY_CODES: tuple[int, ...] = tuple(sorted(set(_KEY_ALIASES.values())))


def resolve_key_code(name_or_code: str | int) -> int | None:
    """Resolve a canonical key name (e.g. 'space', 'left', 'a', 'f1') or integer keycode."""
    if isinstance(name_or_code, int) and not isinstance(name_or_code, bool):
        # Normalize ASCII lowercase letters to Raylib uppercase keycodes
        if ord("a") <= name_or_code <= ord("z"):
            return name_or_code - 32
        return name_or_code
    key_str = str(name_or_code).strip().lower()
    if key_str in _KEY_ALIASES:
        return _KEY_ALIASES[key_str]
    if key_str.startswith("key_"):
        short = key_str[4:]
        if short in _KEY_ALIASES:
            return _KEY_ALIASES[short]
    return None


@dataclass(slots=True)
class CachedTransform:
    """Cached transformed CPU `Surface`, bit-packed `AlphaMask`, and center offset from pivot."""

    surface: Surface
    mask: AlphaMask | None
    center_offset_x: float
    center_offset_y: float


class TransformCache:
    """LRU cache for flip + scale + rotate transforms keyed by `(fpg_id, graph_id, angle, size, flags)`."""

    def __init__(self, maxsize: int = 2048, angle_precision: int = 1, size_precision: int = 1) -> None:
        self.maxsize = max(1, maxsize)
        self.angle_precision = angle_precision
        self.size_precision = size_precision
        self._cache: OrderedDict[tuple[Any, ...], CachedTransform] = OrderedDict()
        self.hits: int = 0
        self.misses: int = 0

    def _make_key(
        self,
        fpg_id: int,
        graph_id: int,
        angle: float,
        size: float,
        flags: int,
    ) -> tuple[int, int, float, float, int]:
        norm_angle = round(angle % 360.0, self.angle_precision)
        if norm_angle == 360.0:
            norm_angle = 0.0
        norm_size = round(max(1.0, size), self.size_precision)
        return (fpg_id, graph_id, norm_angle, norm_size, int(flags & (FLAG_FLIP_H | FLAG_FLIP_V)))

    def get_transformed(
        self,
        fpg_id: int,
        sprite: SpriteEntry,
        angle: float,
        size: float,
        flags: int,
        need_mask: bool = False,
    ) -> CachedTransform:
        key = self._make_key(fpg_id, sprite.id, angle, size, flags)
        entry = self._cache.get(key)
        if entry is not None:
            self.hits += 1
            self._cache.move_to_end(key)
            if need_mask and entry.mask is None:
                entry.mask = AlphaMask.from_surface(entry.surface)
            return entry

        self.misses += 1
        surf = sprite.surface
        flip_h = bool(flags & FLAG_FLIP_H)
        flip_v = bool(flags & FLAG_FLIP_V)

        if flip_h or flip_v:
            surf = surf.flipped(flip_h, flip_v)

        scale = max(0.01, key[3] / 100.0)
        rot_angle = key[2]

        if scale != 1.0:
            new_w = max(1, round(surf.width * scale))
            new_h = max(1, round(surf.height * scale))
            surf = surf.scaled((new_w, new_h), smooth=False)

        if rot_angle != 0.0:
            surf = surf.rotated(rot_angle, smooth=False)

        # Compute offset from control point 0 (pivot) to geometric center of sprite
        w, h = sprite.width, sprite.height
        pivot_x, pivot_y = sprite.get_control_point(0)
        cx = (w / 2.0) - pivot_x
        cy = (h / 2.0) - pivot_y
        if flip_h:
            cx = -cx
        if flip_v:
            cy = -cy
        cx *= scale
        cy *= scale
        if rot_angle != 0.0:
            rad = math.radians(rot_angle)
            cos_a = math.cos(rad)
            sin_a = math.sin(rad)
            rx = cx * cos_a + cy * sin_a
            ry = -cx * sin_a + cy * cos_a
        else:
            rx, ry = cx, cy

        mask = AlphaMask.from_surface(surf) if need_mask else None
        cached = CachedTransform(surface=surf, mask=mask, center_offset_x=rx, center_offset_y=ry)
        self._cache[key] = cached
        if len(self._cache) > self.maxsize:
            self._cache.popitem(last=False)
        return cached

    def clear(self) -> None:
        self._cache.clear()
        self.hits = 0
        self.misses = 0

    def __len__(self) -> int:
        return len(self._cache)


class InputState:
    """Backend-agnostic keyboard, mouse (with 3D delta & cursor lock), text, and gamepad state."""

    def __init__(self) -> None:
        self._held: set[int] = set()
        self._pressed: set[int] = set()
        self._released: set[int] = set()
        self._pending_pressed: set[int] = set()
        self._pending_released: set[int] = set()
        self.mouse_x: float = 0.0
        self.mouse_y: float = 0.0
        self.window_mouse_x: float = 0.0
        self.window_mouse_y: float = 0.0
        self.mouse_dx: float = 0.0
        self.mouse_dy: float = 0.0
        self.cursor_locked: bool = False
        self.mouse_buttons: tuple[bool, bool, bool] = (False, False, False)
        self.mouse_pressed: tuple[bool, bool, bool] = (False, False, False)
        self.mouse_released: set[int] = set()
        self.mouse_wheel: tuple[float, float] = (0.0, 0.0)
        self.text_input: str = ""
        self.window_resized: tuple[int, int] | None = None
        self.pointer_consumed: bool = False
        self.keyboard_consumed: bool = False
        self.gamepad_pressed: set[str] = set()
        self.quit_requested: bool = False

        self._gamepad_axes: dict[tuple[int, int], float] = {}
        self._gamepad_buttons: dict[tuple[int, int], bool] = {}
        self._prev_stick_dirs: set[str] = set()

        # Programmatic injection queues for headless/pytest runs
        self._pending_mouse: dict[str, Any] | None = None
        self._pending_text: str = ""
        self._pending_gamepad_pressed: set[str] = set()
        self._pending_events: list[dict[str, Any]] = []

    def inject_event(self, event: dict[str, Any]) -> None:
        """Queue a canonical event dictionary for the next frame (used in headless tests).

        Supported `event["type"]` values:
        - `"quit"`
        - `"keydown"` / `"keyup"` with `"key": str | int`
        - `"mousedown"` / `"mouseup"` with `"button": 0|1|2`
        - `"mousewheel"` with `"x"`, `"y"`
        - `"textinput"` with `"text": str`
        - `"windowresized"` with `"w"`, `"h"`
        - `"gamepad"` with `"action": "up"|"down"|"left"|"right"|"confirm"|"cancel"`
        - `"joyhat"` with `"value": (hx, hy)`
        - `"joybutton"` with `"button": int`
        """
        self._pending_events.append(dict(event))

    def begin_frame(
        self,
        events: list[dict[str, Any]] | None = None,
        window_size: tuple[int, int] = (320, 240),
        logical_size: tuple[int, int] = (320, 240),
        *,
        polled_held: set[int] | None = None,
        polled_pressed: set[int] | None = None,
        polled_released: set[int] | None = None,
        polled_mouse_pos: tuple[float, float] | None = None,
        polled_mouse_delta: tuple[float, float] | None = None,
        polled_mouse_buttons: tuple[bool, bool, bool] | None = None,
        polled_mouse_pressed: tuple[bool, bool, bool] | None = None,
        polled_mouse_released: set[int] | None = None,
        polled_mouse_wheel: tuple[float, float] | None = None,
        polled_text: str = "",
        polled_gamepad_pressed: set[str] | None = None,
        polled_quit: bool = False,
        polled_resized: tuple[int, int] | None = None,
    ) -> None:
        """Advance input state by one logical frame from backend polling and/or injected events."""
        self._pressed.clear()
        self._released.clear()
        if self._pending_pressed:
            self._pressed.update(self._pending_pressed)
            self._pending_pressed.clear()
        if self._pending_released:
            self._released.update(self._pending_released)
            self._pending_released.clear()

        prev_mouse = self.mouse_buttons
        self.mouse_dx = 0.0
        self.mouse_dy = 0.0
        self.mouse_released = set()
        self.mouse_wheel = (0.0, 0.0)
        self.text_input = ""
        self.window_resized = polled_resized
        self.pointer_consumed = False
        self.keyboard_consumed = False
        self.gamepad_pressed = set()
        if self._pending_gamepad_pressed:
            self.gamepad_pressed.update(self._pending_gamepad_pressed)
            self._pending_gamepad_pressed.clear()

        if polled_quit:
            self.quit_requested = True

        # Merge native polled keyboard state
        if polled_held is not None:
            self._held.update(polled_held)
            # Clear keys no longer held unless injected
            if polled_released:
                self._held.difference_update(polled_released)
        if polled_pressed:
            self._pressed.update(polled_pressed)
            self._held.update(polled_pressed)
        if polled_released:
            self._released.update(polled_released)
            self._held.difference_update(polled_released)

        # Merge native polled mouse state
        win_w = max(1, int(window_size[0]))
        win_h = max(1, int(window_size[1]))
        log_w, log_h = logical_size

        if polled_mouse_pos is not None:
            mx, my = float(polled_mouse_pos[0]), float(polled_mouse_pos[1])
            self.window_mouse_x = mx
            self.window_mouse_y = my
            self.mouse_x = mx * (log_w / win_w)
            self.mouse_y = my * (log_h / win_h)
        if polled_mouse_delta is not None:
            self.mouse_dx = float(polled_mouse_delta[0])
            self.mouse_dy = float(polled_mouse_delta[1])

        if polled_mouse_buttons is not None:
            self.mouse_buttons = polled_mouse_buttons
        if polled_mouse_pressed is not None:
            self.mouse_pressed = polled_mouse_pressed
        else:
            self.mouse_pressed = (
                self.mouse_buttons[0] and not prev_mouse[0],
                self.mouse_buttons[1] and not prev_mouse[1],
                self.mouse_buttons[2] and not prev_mouse[2],
            )
        if polled_mouse_released is not None:
            self.mouse_released.update(polled_mouse_released)
        for i in range(3):
            if prev_mouse[i] and not self.mouse_buttons[i]:
                self.mouse_released.add(i)

        if polled_mouse_wheel is not None:
            self.mouse_wheel = (float(polled_mouse_wheel[0]), float(polled_mouse_wheel[1]))
        if polled_text:
            self.text_input += polled_text
        if polled_gamepad_pressed:
            self.gamepad_pressed.update(polled_gamepad_pressed)

        # Process explicit canonical event dicts (both caller-supplied and queued)
        all_events: list[dict[str, Any]] = []
        if events:
            all_events.extend(events)
        if self._pending_events:
            all_events.extend(self._pending_events)
            self._pending_events.clear()

        down_events = [False, False, False]
        wheel_x, wheel_y = self.mouse_wheel
        for ev in all_events:
            etype = str(ev.get("type", "")).lower()
            if etype == "quit":
                self.quit_requested = True
            elif etype == "keydown":
                code = resolve_key_code(ev.get("key", ""))
                if code is not None:
                    if code not in self._held:
                        self._pressed.add(code)
                    self._held.add(code)
            elif etype == "keyup":
                code = resolve_key_code(ev.get("key", ""))
                if code is not None:
                    self._held.discard(code)
                    self._released.add(code)
            elif etype == "mousedown":
                idx = int(ev.get("button", 0))
                if 0 <= idx < 3:
                    down_events[idx] = True
                    btns = list(self.mouse_buttons)
                    btns[idx] = True
                    self.mouse_buttons = (btns[0], btns[1], btns[2])
            elif etype == "mouseup":
                idx = int(ev.get("button", 0))
                if 0 <= idx < 3:
                    self.mouse_released.add(idx)
                    btns = list(self.mouse_buttons)
                    btns[idx] = False
                    self.mouse_buttons = (btns[0], btns[1], btns[2])
            elif etype == "mousewheel":
                wheel_x += float(ev.get("x", 0.0))
                wheel_y += float(ev.get("y", 0.0))
            elif etype == "textinput":
                txt = str(ev.get("text", ""))
                if txt:
                    self.text_input += txt
            elif etype == "windowresized":
                self.window_resized = (int(ev.get("w", 0)), int(ev.get("h", 0)))
            elif etype == "gamepad":
                act = str(ev.get("action", "")).strip().lower()
                if act:
                    self.gamepad_pressed.add(act)
            elif etype == "joyhat":
                val = ev.get("value", (0, 0))
                hx, hy = int(val[0]), int(val[1])
                if hx < 0:
                    self.gamepad_pressed.add("left")
                elif hx > 0:
                    self.gamepad_pressed.add("right")
                if hy > 0:
                    self.gamepad_pressed.add("up")
                elif hy < 0:
                    self.gamepad_pressed.add("down")
            elif etype == "joybutton":
                btn = int(ev.get("button", -1))
                if btn == 0:
                    self.gamepad_pressed.add("confirm")
                elif btn == 1:
                    self.gamepad_pressed.add("cancel")
                elif btn == 11:
                    self.gamepad_pressed.add("up")
                elif btn == 12:
                    self.gamepad_pressed.add("down")
                elif btn == 13:
                    self.gamepad_pressed.add("left")
                elif btn == 14:
                    self.gamepad_pressed.add("right")

        if any(down_events):
            self.mouse_pressed = (
                self.mouse_pressed[0] or down_events[0],
                self.mouse_pressed[1] or down_events[1],
                self.mouse_pressed[2] or down_events[2],
            )
        self.mouse_wheel = (wheel_x, wheel_y)

        # Apply one-shot programmatic injections (for headless/pytest runs)
        if self._pending_mouse is not None:
            inj = self._pending_mouse
            self._pending_mouse = None
            prev_x, prev_y = self.mouse_x, self.mouse_y
            self.mouse_x = inj["x"]
            self.mouse_y = inj["y"]
            if inj["delta"] is not None:
                self.mouse_dx, self.mouse_dy = inj["delta"]
            else:
                self.mouse_dx = self.mouse_x - prev_x
                self.mouse_dy = self.mouse_y - prev_y
            if inj["window_pos"] is not None:
                self.window_mouse_x, self.window_mouse_y = inj["window_pos"]
            else:
                self.window_mouse_x = inj["x"]
                self.window_mouse_y = inj["y"]
            if inj["buttons"] is not None:
                self.mouse_buttons = inj["buttons"]
            if inj["pressed"] is not None:
                self.mouse_pressed = inj["pressed"]
            else:
                self.mouse_pressed = (
                    self.mouse_buttons[0] and not prev_mouse[0],
                    self.mouse_buttons[1] and not prev_mouse[1],
                    self.mouse_buttons[2] and not prev_mouse[2],
                )
            if inj["released"] is not None:
                self.mouse_released = set(inj["released"])
            else:
                self.mouse_released = {
                    i for i in range(3) if prev_mouse[i] and not self.mouse_buttons[i]
                }
            if inj["wheel"] != (0.0, 0.0):
                self.mouse_wheel = inj["wheel"]

        if self._pending_text:
            self.text_input += self._pending_text
            self._pending_text = ""

    @staticmethod
    def _normalize_mouse_tuple(
        val: tuple[bool, bool, bool] | list[bool] | set[int] | None,
    ) -> tuple[bool, bool, bool] | None:
        if val is None:
            return None
        if isinstance(val, set):
            return (0 in val, 1 in val, 2 in val)
        seq = list(val)
        while len(seq) < 3:
            seq.append(False)
        return (bool(seq[0]), bool(seq[1]), bool(seq[2]))

    @staticmethod
    def _normalize_released_set(
        val: set[int] | tuple[bool, bool, bool] | list[Any] | None,
    ) -> set[int] | None:
        if val is None:
            return None
        if isinstance(val, tuple) and len(val) == 3 and all(isinstance(x, bool) for x in val):
            return {i for i, b in enumerate(val) if b}
        return {int(i) for i in val}

    def inject_mouse(
        self,
        x: float,
        y: float,
        buttons: tuple[bool, bool, bool] | list[bool] | set[int] | None = None,
        pressed: tuple[bool, bool, bool] | list[bool] | set[int] | None = None,
        released: set[int] | tuple[bool, bool, bool] | list[Any] | None = None,
        wheel: tuple[float, float] = (0.0, 0.0),
        *,
        window_pos: tuple[float, float] | None = None,
        delta: tuple[float, float] | None = None,
    ) -> None:
        """Programmatically inject mouse state for headless tests."""
        fx, fy = float(x), float(y)
        norm_buttons = self._normalize_mouse_tuple(buttons)
        norm_pressed = self._normalize_mouse_tuple(pressed)
        norm_released = self._normalize_released_set(released)
        norm_wheel = (float(wheel[0]), float(wheel[1]))
        norm_win = (float(window_pos[0]), float(window_pos[1])) if window_pos is not None else None
        norm_delta = (float(delta[0]), float(delta[1])) if delta is not None else None

        self.mouse_x = fx
        self.mouse_y = fy
        if norm_delta is not None:
            self.mouse_dx, self.mouse_dy = norm_delta
        if norm_win is not None:
            self.window_mouse_x, self.window_mouse_y = norm_win
        else:
            self.window_mouse_x = fx
            self.window_mouse_y = fy
        if norm_buttons is not None:
            self.mouse_buttons = norm_buttons
        if norm_pressed is not None:
            self.mouse_pressed = norm_pressed
        if norm_released is not None:
            self.mouse_released = set(norm_released)
        self.mouse_wheel = norm_wheel

        self._pending_mouse = {
            "x": fx,
            "y": fy,
            "window_pos": norm_win,
            "delta": norm_delta,
            "buttons": norm_buttons,
            "pressed": norm_pressed,
            "released": norm_released,
            "wheel": norm_wheel,
        }

    def inject_text(self, text: str) -> None:
        """Programmatically inject UTF-8 text input for headless tests."""
        s = str(text)
        self.text_input += s
        self._pending_text += s

    def inject_gamepad(self, action: str) -> None:
        """Programmatically inject a normalized gamepad action edge (`up`/`down`/`left`/`right`/`confirm`/`cancel`)."""
        act = str(action).strip().lower()
        if act:
            self.gamepad_pressed.add(act)
            self._pending_gamepad_pressed.add(act)

    def key(self, name_or_code: str | int, *, ignore_ui: bool = False) -> bool:
        """Return True while the specified key is held down."""
        if self.keyboard_consumed and not ignore_ui:
            return False
        code = resolve_key_code(name_or_code)
        return code is not None and code in self._held

    def key_pressed(self, name_or_code: str | int, *, ignore_ui: bool = False) -> bool:
        """Return True only on the frame the specified key was pressed."""
        if self.keyboard_consumed and not ignore_ui:
            return False
        code = resolve_key_code(name_or_code)
        return code is not None and code in self._pressed

    def key_released(self, name_or_code: str | int, *, ignore_ui: bool = False) -> bool:
        """Return True only on the frame the specified key was released."""
        if self.keyboard_consumed and not ignore_ui:
            return False
        code = resolve_key_code(name_or_code)
        return code is not None and code in self._released

    def set_key_state(self, name_or_code: str | int, down: bool) -> None:
        """Programmatically inject key state (useful for testing/headless runs)."""
        code = resolve_key_code(name_or_code)
        if code is None:
            return
        if down:
            if code not in self._held:
                self._pressed.add(code)
                self._pending_pressed.add(code)
            self._held.add(code)
        else:
            if code in self._held:
                self._released.add(code)
                self._pending_released.add(code)
            self._held.discard(code)

    def set_gamepad_state(
        self,
        axes: dict[tuple[int, int], float] | None = None,
        buttons: dict[tuple[int, int], bool] | None = None,
    ) -> None:
        if axes is not None:
            self._gamepad_axes = axes
        if buttons is not None:
            self._gamepad_buttons = buttons

    def gamepad_axis(self, axis: int, joy_index: int = 0) -> float:
        return float(self._gamepad_axes.get((int(joy_index), int(axis)), 0.0))

    def gamepad_button(self, button: int, joy_index: int = 0) -> bool:
        return bool(self._gamepad_buttons.get((int(joy_index), int(button)), False))


class Renderer:
    """High-level Renderer coordinating regions, TransformCache, and the active `EngineBackend`."""

    def __init__(
        self,
        width: int = 320,
        height: int = 240,
        scale: int = 2,
        title: str = "Divyr",
        smooth_scale: bool = False,
        headless: bool = False,
        clear_color: tuple[int, int, int] = (15, 17, 26),
        cache_size: int = 2048,
        backend_name: str = "auto",
        msaa: bool = False,
        vsync: bool = True,
    ) -> None:
        self.logical_width = max(1, int(width))
        self.logical_height = max(1, int(height))
        self.scale = max(1, int(scale))
        self.title = title
        self.smooth_scale = bool(smooth_scale)
        self.headless = bool(headless)
        self.clear_color = clear_color
        self.msaa = bool(msaa)
        self.vsync = bool(vsync)

        self.cache = TransformCache(maxsize=cache_size)
        self.regions: dict[int, Rect] = {
            0: Rect(0, 0, self.logical_width, self.logical_height)
        }

        chosen = str(backend_name).strip().lower()
        if self.headless or chosen == "headless":
            from .backends.headless_backend import HeadlessBackend

            self.backend: EngineBackend = HeadlessBackend(
                width=self.logical_width,
                height=self.logical_height,
                scale=self.scale,
                smooth_scale=self.smooth_scale,
            )
            self.headless = True
        else:
            from .backends.raylib_backend import RaylibBackend

            self.backend = RaylibBackend(
                width=self.logical_width,
                height=self.logical_height,
                scale=self.scale,
                title=self.title,
                smooth_scale=self.smooth_scale,
                msaa=self.msaa,
                vsync=self.vsync,
            )

        self._initialized = False
        self._text_input_active = False

    @property
    def backend_name(self) -> str:
        return self.backend.name

    @property
    def canvas(self) -> Surface | None:
        return self.backend.canvas

    @canvas.setter
    def canvas(self, value: Surface | None) -> None:
        self.backend.canvas = value

    @property
    def window(self) -> Surface | None:
        return self.backend.window

    @window.setter
    def window(self, value: Surface | None) -> None:
        self.backend.window = value

    @property
    def last_draw_calls(self) -> int:
        return int(getattr(self.backend, "last_draw_calls", 0))

    @property
    def last_triangles(self) -> int:
        return int(getattr(self.backend, "last_triangles", 0))

    def set_text_input_enabled(self, enabled: bool) -> None:
        want = bool(enabled)
        self._text_input_active = want
        self.backend.set_text_input_enabled(want)

    def set_cursor_locked(self, locked: bool) -> None:
        self.backend.set_cursor_locked(bool(locked))

    def init(self) -> None:
        if self._initialized:
            return
        self.backend.init()
        self._initialized = True

    def shutdown(self) -> None:
        if self._initialized:
            self.backend.shutdown()
            self._initialized = False
        self._text_input_active = False

    def define_region(self, region_id: int, x: int, y: int, width: int, height: int) -> None:
        """Define a clipping region (region 0 is reserved for full screen)."""
        if region_id == 0:
            return
        self.regions[region_id] = Rect(int(x), int(y), int(width), int(height))

    def get_region_rect(self, region_id: int) -> Rect:
        return self.regions.get(region_id, self.regions[0])

    def get_process_draw_info(
        self,
        proc: Process,
        need_mask: bool = False,
        camera_offset: tuple[float, float] = (0.0, 0.0),
    ) -> tuple[CachedTransform, float, float] | None:
        """Return `(CachedTransform, blit_x, blit_y)` for a 2D `Process`, or None if not drawable."""
        if proc.graph is None or proc.graph == 0 or proc.alpha <= 0 or proc.size <= 0:
            return None
        fpg_obj = proc.resolve_fpg()
        if fpg_obj is None:
            return None
        sprite = fpg_obj.get(proc.graph)
        if sprite is None:
            return None

        cached = self.cache.get_transformed(
            fpg_id=fpg_obj.id,
            sprite=sprite,
            angle=proc.angle,
            size=proc.size,
            flags=proc.flags,
            need_mask=need_mask,
        )
        screen_x = proc.x - camera_offset[0]
        screen_y = proc.y - camera_offset[1]
        surf_w, surf_h = cached.surface.get_size()
        blit_x = screen_x + cached.center_offset_x - (surf_w / 2.0)
        blit_y = screen_y + cached.center_offset_y - (surf_h / 2.0)
        return (cached, blit_x, blit_y)

    def render_frame(
        self,
        processes: list[Process],
        scroll_manager: ScrollManager | None = None,
        text_manager: TextManager | None = None,
        ui_manager: UIManager | None = None,
        scene_3d: Scene3D | None = None,
        collision_3d: CollisionSystem3D | None = None,
        vfx: Any = None,
        lighting_2d: Any = None,
    ) -> None:
        if not self._initialized:
            self.init()
        self.backend.render_frame(
            processes=processes,
            scroll_manager=scroll_manager,
            text_manager=text_manager,
            ui_manager=ui_manager,
            scene_3d=scene_3d,
            collision_3d=collision_3d,
            regions=self.regions,
            clear_color=self.clear_color,
            transform_cache=self.cache,
            vfx=vfx,
            lighting_2d=lighting_2d,
        )

    def window_size(self) -> tuple[int, int]:
        return self.backend.window_size()
