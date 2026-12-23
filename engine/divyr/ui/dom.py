"""UI DOM tree (`UIElement`, `UIDocument`), events (`UIEvent`), widgets, and reactive data binding."""

from __future__ import annotations

import re
from collections.abc import Callable, Iterator
from dataclasses import dataclass
from enum import IntFlag
from pathlib import Path
from typing import TYPE_CHECKING, Any

from .css import (
    ActiveTransition,
    ComputedStyle,
    StyleSheet,
    canonical_tag,
    match_selector,
    parse_inline_style,
    parse_selector,
    step_node_transitions,
)

if TYPE_CHECKING:
    from ..backends.base import Surface
    from ..fpg import Fpg


class DirtyFlags(IntFlag):
    """3-level dirty tracking for 60fps UI updates without redundant layout or repaint."""

    NONE = 0
    STYLE = 1
    LAYOUT = 2
    PAINT = 4
    ALL = STYLE | LAYOUT | PAINT


@dataclass
class UIEvent:
    """Event dispatched through the UI DOM tree with bubbling and `stop_propagation()`."""

    type: str
    target: UIElement
    current_target: UIElement | None = None
    x: float = 0.0
    y: float = 0.0
    button: int = 0
    key: int | None = None
    value: Any = None
    propagation_stopped: bool = False
    default_prevented: bool = False

    def stop_propagation(self) -> None:
        self.propagation_stopped = True

    def prevent_default(self) -> None:
        self.default_prevented = True


class _StyleProxy:
    """Dict-like wrapper around `UIElement.inline_style` that marks the document dirty on mutation."""

    __slots__ = ("_el",)

    def __init__(self, el: UIElement) -> None:
        self._el = el

    def __getitem__(self, key: str) -> str:
        return self._el.inline_style[key]

    def __setitem__(self, key: str, value: str) -> None:
        k = key if key.startswith("--") else key.strip().lower()
        v = str(value).strip()
        if not v:
            self._el.inline_style.pop(k, None)
        else:
            self._el.inline_style[k] = v
        self._el.mark_dirty(DirtyFlags.ALL)

    def __delitem__(self, key: str) -> None:
        k = key if key.startswith("--") else key.strip().lower()
        if k in self._el.inline_style:
            del self._el.inline_style[k]
            self._el.mark_dirty(DirtyFlags.ALL)

    def __contains__(self, key: object) -> bool:
        if not isinstance(key, str):
            return False
        k = key if key.startswith("--") else key.strip().lower()
        return k in self._el.inline_style

    def get(self, key: str, default: str | None = None) -> str | None:
        k = key if key.startswith("--") else key.strip().lower()
        return self._el.inline_style.get(k, default)

    def update(self, mapping: dict[str, str]) -> None:
        changed = False
        for key, value in mapping.items():
            k = key if key.startswith("--") else key.strip().lower()
            v = str(value).strip()
            if not v:
                if k in self._el.inline_style:
                    del self._el.inline_style[k]
                    changed = True
            elif self._el.inline_style.get(k) != v:
                self._el.inline_style[k] = v
                changed = True
        if changed:
            self._el.mark_dirty(DirtyFlags.ALL)

    def clear(self) -> None:
        if self._el.inline_style:
            self._el.inline_style.clear()
            self._el.mark_dirty(DirtyFlags.ALL)

    def items(self):
        return self._el.inline_style.items()

    def keys(self):
        return self._el.inline_style.keys()

    def values(self):
        return self._el.inline_style.values()

    def __len__(self) -> int:
        return len(self._el.inline_style)

    def __repr__(self) -> str:
        return f"_StyleProxy({self._el.inline_style!r})"


_TEMPLATE_RE = re.compile(r"\{\{\s*(.+?)\s*\}\}")
_SAFE_BUILTINS: dict[str, Any] = {
    "int": int,
    "float": float,
    "str": str,
    "bool": bool,
    "round": round,
    "min": min,
    "max": max,
    "abs": abs,
    "len": len,
}


def _split_expr_and_format(raw: str) -> tuple[str, str | None]:
    depth = 0
    quote: str | None = None
    for idx, ch in enumerate(raw):
        if quote is not None:
            if ch == quote:
                quote = None
        elif ch in ('"', "'"):
            quote = ch
        elif ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth = max(0, depth - 1)
        elif ch == ":" and depth == 0:
            return raw[:idx].strip(), raw[idx + 1 :].strip()
    return raw.strip(), None


class _BindingNamespace(dict[str, Any]):
    def __init__(self, source: Any, overrides: dict[str, Any]) -> None:
        super().__init__()
        self._source = source
        self._overrides = overrides

    def __getitem__(self, key: str) -> Any:
        if key in self._overrides:
            return self._overrides[key]
        src = self._source
        if isinstance(src, dict) and key in src:
            return src[key]
        if src is not None and hasattr(src, key):
            return getattr(src, key)
        if key in _SAFE_BUILTINS:
            return _SAFE_BUILTINS[key]
        raise KeyError(key)

    def __contains__(self, key: object) -> bool:
        if not isinstance(key, str):
            return False
        if key in self._overrides:
            return True
        src = self._source
        if isinstance(src, dict) and key in src:
            return True
        if src is not None and hasattr(src, key):
            return True
        return key in _SAFE_BUILTINS


_SIMPLE_PATH_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)*$")


def evaluate_template(template: str, source: Any, overrides: dict[str, Any]) -> str:
    if "{{" not in template:
        return template

    ns: _BindingNamespace | None = None

    def _eval_expr(expr: str) -> Any:
        nonlocal ns
        if _SIMPLE_PATH_RE.match(expr):
            parts = expr.split(".")
            first = parts[0]
            if first in overrides:
                cur = overrides[first]
            elif isinstance(source, dict) and first in source:
                cur = source[first]
            elif source is not None and hasattr(source, first):
                cur = getattr(source, first)
            else:
                return ""
            for attr in parts[1:]:
                cur = cur.get(attr, "") if isinstance(cur, dict) else getattr(cur, attr, "")
            return cur

        if ns is None:
            ns = _BindingNamespace(source, overrides)
        try:
            return eval(expr, {"__builtins__": {}}, ns)
        except (
            NameError,
            KeyError,
            AttributeError,
            TypeError,
            ValueError,
            SyntaxError,
            ZeroDivisionError,
            IndexError,
        ):
            return ""

    def _replace(match: re.Match[str]) -> str:
        inner = match.group(1)
        expr, fmt_spec = _split_expr_and_format(inner)
        val = _eval_expr(expr)
        if val is None:
            return ""
        if fmt_spec:
            try:
                return format(val, fmt_spec)
            except (ValueError, TypeError):
                try:
                    return format(float(val), fmt_spec)
                except (ValueError, TypeError):
                    return str(val)
        return str(val)

    return _TEMPLATE_RE.sub(_replace, template)


class UIElement:
    """A single node in a `UIDocument` DOM tree."""

    def __init__(
        self,
        tag: str,
        *,
        id: str = "",
        classes: list[str] | set[str] | tuple[str, ...] | None = None,
        attrs: dict[str, str] | None = None,
        text: str = "",
        inline_style: dict[str, str] | str | None = None,
        node_id: str = "",
    ) -> None:
        self.tag: str = canonical_tag(tag)
        self.node_id: str = node_id
        self.id: str = id.strip()
        self.classes: set[str] = set()
        if classes:
            for c in classes:
                cs = c.strip()
                if cs:
                    self.classes.add(cs)
        self.attrs: dict[str, str] = dict(attrs) if attrs else {}
        if self.id and "id" not in self.attrs:
            self.attrs["id"] = self.id

        self._text: str = text
        self._text_template: str | None = text if "{{" in text else None
        self._attr_templates: dict[str, str] = {
            k: v for k, v in self.attrs.items() if isinstance(v, str) and "{{" in v
        }
        self._last_bound_attrs: dict[str, str] = {}

        if isinstance(inline_style, str):
            self.inline_style: dict[str, str] = parse_inline_style(inline_style)
        elif inline_style:
            self.inline_style = {
                (k if k.startswith("--") else k.strip().lower()): str(v).strip()
                for k, v in inline_style.items()
                if str(v).strip()
            }
        else:
            self.inline_style = {}

        self.parent: UIElement | None = None
        self.children: list[UIElement] = []
        self.document: UIDocument | None = None

        # Computed styling, transitions & layout geometry
        self.computed_style: ComputedStyle = ComputedStyle()
        self._target_style: ComputedStyle | None = None
        self.fill_style: ComputedStyle | None = None
        self.thumb_style: ComputedStyle | None = None
        self._active_transitions: dict[str, ActiveTransition] = {}
        self._style_resolved: bool = False
        self.computed_rect: tuple[float, float, float, float] = (0.0, 0.0, 0.0, 0.0)
        self.content_rect: tuple[float, float, float, float] = (0.0, 0.0, 0.0, 0.0)
        self.resolved_margin: tuple[float, float, float, float] = (0.0, 0.0, 0.0, 0.0)
        self.resolved_padding: tuple[float, float, float, float] = (0.0, 0.0, 0.0, 0.0)
        self.resolved_border: tuple[float, float, float, float] = (0.0, 0.0, 0.0, 0.0)
        self.layout_visible: bool = True

        # Scroll container state
        self.scroll_x: float = 0.0
        self.scroll_y: float = 0.0
        self.scroll_content_w: float = 0.0
        self.scroll_content_h: float = 0.0

        # Text input caret state
        init_val = self.attrs.get("value", "") if self.tag == "input" else ""
        self.caret_pos: int = len(init_val) if "{{" not in init_val else 0
        self._caret_timer: float = 0.0

        # Interactive & pseudo-class states
        self.hovered: bool = False
        self.active: bool = False
        self.focused: bool = False
        self._disabled: bool = "disabled" in self.attrs and self.attrs["disabled"].lower() not in (
            "false",
            "0",
            "no",
        )

        # Per-frame polled states
        self.clicked: bool = False
        self.pressed: bool = False
        self.changed: bool = False
        self.submitted: bool = False

        # Event callbacks
        self._listeners: dict[str, list[Callable[[UIEvent], Any]]] = {}

    # ---- Properties ----

    @property
    def style(self) -> _StyleProxy:
        return _StyleProxy(self)

    @property
    def text(self) -> str:
        return self._text

    @text.setter
    def text(self, value: str) -> None:
        new_val = str(value)
        if new_val != self._text:
            self._text = new_val
            if self.computed_style.width.is_auto or self.computed_style.height.is_auto:
                self.mark_dirty(DirtyFlags.LAYOUT | DirtyFlags.PAINT)
            else:
                self.mark_dirty(DirtyFlags.PAINT)

    @property
    def placeholder(self) -> str:
        return self.attrs.get("placeholder", "")

    @placeholder.setter
    def placeholder(self, val: str) -> None:
        s = str(val)
        if self.attrs.get("placeholder") != s:
            self.attrs["placeholder"] = s
            self.mark_dirty(DirtyFlags.PAINT)

    @property
    def maxlength(self) -> int | None:
        raw = self.attrs.get("maxlength")
        if raw is None:
            return None
        try:
            n = int(raw)
            return n if n >= 0 else None
        except ValueError:
            return None

    @property
    def min(self) -> float:
        raw = self.attrs.get("min", "0")
        try:
            return float(raw)
        except (ValueError, TypeError):
            return 0.0

    @min.setter
    def min(self, val: float | str) -> None:
        s = str(val)
        if self.attrs.get("min") != s:
            self.attrs["min"] = s
            self.mark_dirty(DirtyFlags.PAINT)

    @property
    def max(self) -> float:
        raw = self.attrs.get("max", "100")
        try:
            v = float(raw)
            if self.tag == "slider":
                return v if v > self.min else self.min + 1.0
            return v if v > 0 else 100.0
        except (ValueError, TypeError):
            return 100.0

    @max.setter
    def max(self, val: float | str) -> None:
        s = str(val)
        if self.attrs.get("max") != s:
            self.attrs["max"] = s
            self.mark_dirty(DirtyFlags.PAINT)

    @property
    def step(self) -> float:
        raw = self.attrs.get("step", "1")
        try:
            return max(0.0, float(raw))
        except (ValueError, TypeError):
            return 1.0

    @step.setter
    def step(self, val: float | str) -> None:
        s = str(val)
        if self.attrs.get("step") != s:
            self.attrs["step"] = s

    @property
    def value(self) -> Any:
        if self.tag == "input":
            return self.attrs.get("value", "")
        raw = self.attrs.get("value", "0")
        try:
            v = float(raw)
        except (ValueError, TypeError):
            v = self.min if self.tag == "slider" else 0.0
        if self.tag == "slider":
            return max(self.min, min(self.max, v))
        return v

    @value.setter
    def value(self, val: Any) -> None:
        if self.tag == "input":
            s = str(val)
            ml = self.maxlength
            if ml is not None:
                s = s[:ml]
            if self.attrs.get("value") != s:
                self.attrs["value"] = s
                self.caret_pos = max(0, min(self.caret_pos, len(s)))
                self.changed = True
                self.mark_dirty(DirtyFlags.PAINT)
            return

        if self.tag == "slider":
            try:
                num = float(val)
            except (ValueError, TypeError):
                num = self.min
            self.set_slider_value(num, emit_change=False)
            return

        s = str(val)
        if self.attrs.get("value") != s:
            self.attrs["value"] = s
            self.changed = True
            self.mark_dirty(DirtyFlags.PAINT)

    def set_slider_value(self, raw_val: float, *, emit_change: bool = False) -> bool:
        """Clamp and snap `<slider>` value to `[min, max]` and `step`."""
        lo = self.min
        hi = self.max
        clamped = max(lo, min(hi, float(raw_val)))
        st = self.step
        if st > 0.0:
            steps = round((clamped - lo) / st)
            clamped = max(lo, min(hi, lo + steps * st))
            # Avoid float noise like 0.30000000000000004
            clamped = round(clamped, 6)

        prev = self.value
        formatted = str(int(clamped)) if clamped == int(clamped) else f"{clamped:g}"
        if abs(clamped - float(prev)) < 1e-6 and self.attrs.get("value") == formatted:
            return False

        self.attrs["value"] = formatted
        self.changed = True
        self.mark_dirty(DirtyFlags.PAINT)
        if emit_change:
            self.emit(UIEvent(type="change", target=self, value=clamped))
        return True

    @property
    def src(self) -> str:
        return self.attrs.get("src", "")

    @src.setter
    def src(self, val: str) -> None:
        if self.attrs.get("src") != val:
            self.attrs["src"] = val
            self.mark_dirty(DirtyFlags.LAYOUT | DirtyFlags.PAINT)

    @property
    def tabindex(self) -> int | None:
        raw = self.attrs.get("tabindex")
        if raw is not None:
            try:
                return int(raw)
            except ValueError:
                return None
        if self.tag in ("button", "input", "slider"):
            return 0
        return None

    @tabindex.setter
    def tabindex(self, val: int | None) -> None:
        if val is None:
            self.attrs.pop("tabindex", None)
        else:
            self.attrs["tabindex"] = str(int(val))

    @property
    def disabled(self) -> bool:
        return self._disabled

    @disabled.setter
    def disabled(self, val: bool) -> None:
        flag = bool(val)
        if flag != self._disabled:
            self._disabled = flag
            if flag:
                self.attrs["disabled"] = "true"
                self.hovered = False
                self.active = False
                self.focused = False
            else:
                self.attrs.pop("disabled", None)
            self.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)

    @property
    def is_focusable(self) -> bool:
        if self._disabled or not self.layout_visible:
            return False
        if self.computed_style.display == "none" or self.computed_style.visibility == "hidden":
            return False
        ti = self.tabindex
        return ti is not None and ti >= 0

    @property
    def is_interactive(self) -> bool:
        if self._disabled:
            return False
        if self.computed_style.pointer_events == "none":
            return False
        if self.tag in ("button", "input", "slider"):
            return True
        if self.tabindex is not None and self.tabindex >= 0:
            return True
        return bool(self._listeners.get("click"))

    # ---- Scroll Container Helpers ----

    @property
    def is_scrollable(self) -> bool:
        st = self.computed_style
        return (
            self.tag == "scroll"
            or st.overflow in ("scroll", "auto")
            or st.overflow_y in ("scroll", "auto")
            or st.overflow_x in ("scroll", "auto")
        )

    @property
    def max_scroll_x(self) -> float:
        return max(0.0, self.scroll_content_w - self.content_rect[2])

    @property
    def max_scroll_y(self) -> float:
        return max(0.0, self.scroll_content_h - self.content_rect[3])

    def scroll_to(self, y: float, x: float | None = None) -> None:
        """Scroll container to `(x, y)` clamped within scrollable bounds."""
        new_y = max(0.0, min(self.max_scroll_y, float(y)))
        new_x = self.scroll_x if x is None else max(0.0, min(self.max_scroll_x, float(x)))
        if abs(new_y - self.scroll_y) > 1e-4 or abs(new_x - self.scroll_x) > 1e-4:
            self.scroll_y = new_y
            self.scroll_x = new_x
            self.mark_dirty(DirtyFlags.PAINT)

    def scroll_by(self, dy: float, dx: float = 0.0) -> bool:
        """Scroll container by `(dx, dy)` and return True if the scroll offset changed."""
        old_x, old_y = self.scroll_x, self.scroll_y
        self.scroll_to(old_y + dy, old_x + dx)
        return abs(self.scroll_y - old_y) > 1e-4 or abs(self.scroll_x - old_x) > 1e-4

    def pseudo_states(self) -> list[str]:
        states: list[str] = []
        if self.hovered:
            states.append("hover")
        if self.active:
            states.append("active")
        if self.focused:
            states.append("focus")
        if self._disabled:
            states.append("disabled")
        return states

    def bindings_dict(self) -> dict[str, str]:
        out: dict[str, str] = {}
        if self._text_template is not None:
            out["text"] = self._text_template
        for k, v in self._attr_templates.items():
            out[k] = v
        return out

    # ---- Class Operations ----

    def add_class(self, *names: str) -> UIElement:
        changed = False
        for name in names:
            for token in name.split():
                if token and token not in self.classes:
                    self.classes.add(token)
                    changed = True
        if changed:
            self.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
        return self

    def remove_class(self, *names: str) -> UIElement:
        changed = False
        for name in names:
            for token in name.split():
                if token in self.classes:
                    self.classes.remove(token)
                    changed = True
        if changed:
            self.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
        return self

    def toggle_class(self, name: str, force: bool | None = None) -> bool:
        token = name.strip()
        if not token:
            return False
        has_it = token in self.classes
        want = (not has_it) if force is None else bool(force)
        if want and not has_it:
            self.classes.add(token)
            self.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
        elif not want and has_it:
            self.classes.remove(token)
            self.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
        return want

    def has_class(self, name: str) -> bool:
        return name.strip() in self.classes

    # ---- Tree Operations ----

    def append_child(self, child: UIElement) -> UIElement:
        if child.parent is not None:
            child.parent.remove_child(child)
        child.parent = self
        self.children.append(child)
        if self.document is not None:
            self.document._attach_subtree(child)
            self.document.mark_dirty(DirtyFlags.ALL)
        return child

    def insert_before(self, child: UIElement, ref: UIElement | None) -> UIElement:
        if ref is None:
            return self.append_child(child)
        if child.parent is not None:
            child.parent.remove_child(child)
        idx = self.children.index(ref)
        child.parent = self
        self.children.insert(idx, child)
        if self.document is not None:
            self.document._attach_subtree(child)
            self.document.mark_dirty(DirtyFlags.ALL)
        return child

    def remove_child(self, child: UIElement) -> UIElement:
        self.children.remove(child)
        child.parent = None
        if self.document is not None:
            self.document._detach_subtree(child)
            self.document.mark_dirty(DirtyFlags.ALL)
        return child

    def clear_children(self) -> None:
        if not self.children:
            return
        for child in list(self.children):
            child.parent = None
            if self.document is not None:
                self.document._detach_subtree(child)
        self.children.clear()
        self.mark_dirty(DirtyFlags.ALL)

    def walk(self) -> Iterator[UIElement]:
        yield self
        for child in self.children:
            yield from child.walk()

    def iter_descendants(self) -> Iterator[UIElement]:
        for child in self.children:
            yield from child.walk()

    # ---- Dirty Notification ----

    def mark_dirty(self, flags: DirtyFlags = DirtyFlags.ALL) -> None:
        if self.document is not None:
            self.document.mark_dirty(flags)

    # ---- Selector Queries ----

    def query(self, selector: str) -> UIElement | None:
        parsed = parse_selector(selector)
        if parsed is None:
            return None
        for node in self.iter_descendants():
            if match_selector(node, parsed):
                return node
        return None

    def query_all(self, selector: str) -> list[UIElement]:
        parsed = parse_selector(selector)
        if parsed is None:
            return []
        return [node for node in self.iter_descendants() if match_selector(node, parsed)]

    # ---- Events ----

    def on(self, event_type: str, callback: Callable[[UIEvent], Any]) -> UIElement:
        ev = event_type.strip().lower()
        self._listeners.setdefault(ev, []).append(callback)
        return self

    def off(self, event_type: str, callback: Callable[[UIEvent], Any] | None = None) -> UIElement:
        ev = event_type.strip().lower()
        if ev not in self._listeners:
            return self
        if callback is None:
            self._listeners.pop(ev, None)
        else:
            self._listeners[ev] = [cb for cb in self._listeners[ev] if cb is not callback]
        return self

    def emit(self, event: UIEvent, *, bubble: bool = True) -> UIEvent:
        cur: UIElement | None = self
        while cur is not None:
            event.current_target = cur
            listeners = list(cur._listeners.get(event.type, ()))
            for cb in listeners:
                cb(event)
            if not bubble or event.propagation_stopped:
                break
            cur = cur.parent
        return event

    # ---- IPC Serialization ----

    def to_ipc_summary(self) -> dict[str, Any]:
        rx, ry, rw, rh = self.computed_rect
        vis = (
            self.layout_visible
            and self.computed_style.display != "none"
            and self.computed_style.visibility != "hidden"
        )
        return {
            "node_id": self.node_id,
            "tag": self.tag,
            "id": self.id if self.id else None,
            "classes": sorted(self.classes),
            "rect": [round(rx, 2), round(ry, 2), round(rw, 2), round(rh, 2)],
            "visible": bool(vis),
            "interactive": bool(self.is_interactive),
            "pseudo_states": self.pseudo_states(),
            "children": [c.to_ipc_summary() for c in self.children],
        }

    def to_ipc_detail(self, doc_id: str) -> dict[str, Any]:
        rx, ry, rw, rh = self.computed_rect
        cx, cy, cw, ch = self.content_rect
        vis = (
            self.layout_visible
            and self.computed_style.display != "none"
            and self.computed_style.visibility != "hidden"
        )
        ipc_val: str | float | None = (
            self.value if self.tag in ("input", "slider", "progress") else None
        )
        return {
            "doc_id": doc_id,
            "node_id": self.node_id,
            "tag": self.tag,
            "id": self.id if self.id else None,
            "classes": sorted(self.classes),
            "rect": [round(rx, 2), round(ry, 2), round(rw, 2), round(rh, 2)],
            "visible": bool(vis),
            "interactive": bool(self.is_interactive),
            "pseudo_states": self.pseudo_states(),
            "text": self._text,
            "value": ipc_val,
            "scroll_offset": [round(self.scroll_x, 2), round(self.scroll_y, 2)],
            "attrs": dict(self.attrs),
            "inline_style": dict(self.inline_style),
            "computed_style": self.computed_style.to_css_dict(),
            "box_model": {
                "content": [round(cx, 2), round(cy, 2), round(cw, 2), round(ch, 2)],
                "padding": [round(v, 2) for v in self.resolved_padding],
                "border": [round(v, 2) for v in self.resolved_border],
                "margin": [round(v, 2) for v in self.resolved_margin],
            },
            "bindings": self.bindings_dict(),
        }

    def __repr__(self) -> str:
        ident = f"#{self.id}" if self.id else ""
        cls = "".join(f".{c}" for c in sorted(self.classes))
        return f"<UIElement {self.tag}{ident}{cls} node_id={self.node_id!r}>"


class UIDocument:
    """Root container for a loaded `.dui` tree, linked `.dcss` stylesheets, bindings, and render cache."""

    def __init__(
        self,
        root: UIElement,
        *,
        doc_id: str = "doc_1",
        path: str | Path = "",
        stylesheets: list[StyleSheet] | None = None,
        linked_stylesheet_paths: list[Path] | None = None,
        z: int = -500,
        owner_pid: int | None = None,
        visible: bool = True,
        region: int = 0,
        coordinate_space: str = "logical",
        fpgs: dict[str, Fpg] | None = None,
    ) -> None:
        self.doc_id: str = doc_id
        self.path: str = str(path)
        self.source_path: Path | None = Path(path) if path else None
        self.z: int = int(z)
        self.owner_pid: int | None = owner_pid
        self.visible: bool = bool(visible)
        self.region: int = int(region)
        self.coordinate_space: str = "window" if str(coordinate_space).lower() == "window" else "logical"
        self.stylesheets: list[StyleSheet] = list(stylesheets) if stylesheets else []
        self.linked_stylesheet_paths: list[Path] = (
            list(linked_stylesheet_paths) if linked_stylesheet_paths else []
        )
        self.fpgs: dict[str, Fpg] = dict(fpgs) if fpgs else {}

        self._next_node_seq: int = 0
        self._nodes_by_id: dict[str, UIElement] = {}
        self.root: UIElement = root
        self._attach_subtree(root)

        self.dirty: DirtyFlags = DirtyFlags.ALL
        self._cached_surface: Surface | None = None
        self._last_viewport: tuple[int, int] = (0, 0)

        # Reactive data binding
        self._binding_source: Any = None
        self._binding_overrides: dict[str, Any] = {}

        # Input tracking per document
        self.hovered_node: UIElement | None = None
        self.active_node: UIElement | None = None
        self.focused_node: UIElement | None = None
        self._clicked_nodes: set[UIElement] = set()

    def _attach_subtree(self, node: UIElement) -> None:
        for el in node.walk():
            el.document = self
            if not el.node_id:
                el.node_id = f"n{self._next_node_seq}"
                self._next_node_seq += 1
            self._nodes_by_id[el.node_id] = el

    def _detach_subtree(self, node: UIElement) -> None:
        for el in node.walk():
            self._nodes_by_id.pop(el.node_id, None)
            if self.hovered_node is el:
                self.hovered_node = None
            if self.active_node is el:
                self.active_node = None
            if self.focused_node is el:
                self.focused_node = None
            self._clicked_nodes.discard(el)
            el.document = None

    def mark_dirty(self, flags: DirtyFlags = DirtyFlags.ALL) -> None:
        self.dirty |= flags

    def get_node(self, node_id: str) -> UIElement | None:
        return self._nodes_by_id.get(node_id)

    @property
    def node_count(self) -> int:
        return len(self._nodes_by_id)

    # ---- Queries ----

    def query(self, selector: str) -> UIElement | None:
        parsed = parse_selector(selector)
        if parsed is None:
            return None
        for node in self.root.walk():
            if match_selector(node, parsed):
                return node
        return None

    def query_all(self, selector: str) -> list[UIElement]:
        parsed = parse_selector(selector)
        if parsed is None:
            return []
        return [node for node in self.root.walk() if match_selector(node, parsed)]

    # ---- Frame-Polled Event & Widget Ergonomics ----

    def begin_input_frame(self) -> None:
        for node in self._clicked_nodes:
            node.clicked = False
        self._clicked_nodes.clear()
        for node in self._nodes_by_id.values():
            node.pressed = False
            node.changed = False
            node.submitted = False

    def record_click(self, el: UIElement) -> None:
        el.clicked = True
        self._clicked_nodes.add(el)

    def clicked(self, selector_or_el: str | UIElement) -> bool:
        el = self.query(selector_or_el) if isinstance(selector_or_el, str) else selector_or_el
        return bool(el is not None and el.clicked)

    def hovered(self, selector_or_el: str | UIElement) -> bool:
        el = self.query(selector_or_el) if isinstance(selector_or_el, str) else selector_or_el
        return bool(el is not None and el.hovered)

    def value(self, selector_or_el: str | UIElement) -> Any:
        """Return current value of a matched `<input>`, `<slider>`, or `<progress>` element."""
        el = self.query(selector_or_el) if isinstance(selector_or_el, str) else selector_or_el
        return el.value if el is not None else None

    def focus(self, selector_or_el: str | UIElement | None) -> bool:
        target = self.query(selector_or_el) if isinstance(selector_or_el, str) else selector_or_el
        if target is self.focused_node:
            return target is not None

        prev = self.focused_node
        if prev is not None:
            prev.focused = False
            prev.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
            prev.emit(UIEvent(type="blur", target=prev), bubble=False)

        if target is not None and not target.disabled:
            self.focused_node = target
            target.focused = True
            if target.tag == "input":
                target.caret_pos = len(str(target.value))
                target._caret_timer = 0.0
            target.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
            target.emit(UIEvent(type="focus", target=target), bubble=False)
            return True

        self.focused_node = None
        return False

    # ---- Reactive Data Binding & Transitions ----

    def bind(self, source: Any) -> UIDocument:
        self._binding_source = source
        self.sync_bindings()
        return self

    def set(self, key: str, value: Any) -> UIDocument:
        if self._binding_overrides.get(key) != value:
            self._binding_overrides[key] = value
            self.sync_bindings()
        return self

    def sync_bindings(self) -> bool:
        """Evaluate all `{{ expr }}` templates; mark dirty ONLY when resolved values change."""
        if self._binding_source is None and not self._binding_overrides:
            return False

        any_changed = False
        src = self._binding_source
        ov = self._binding_overrides

        for node in self._nodes_by_id.values():
            if node._text_template is not None:
                resolved = evaluate_template(node._text_template, src, ov)
                if resolved != node._text:
                    node.text = resolved
                    any_changed = True

            if node._attr_templates:
                for attr_name, tmpl in node._attr_templates.items():
                    resolved = evaluate_template(tmpl, src, ov)
                    # For interactive value-bearing widgets, only push when bound value itself changed
                    # so live typing/dragging is never clobbered on the next frame.
                    if attr_name == "value" and node.tag in ("input", "slider"):
                        if node._last_bound_attrs.get(attr_name) == resolved:
                            continue
                        node._last_bound_attrs[attr_name] = resolved
                        node.value = resolved
                        any_changed = True
                        continue

                    if node.attrs.get(attr_name) != resolved:
                        node.attrs[attr_name] = resolved
                        node._last_bound_attrs[attr_name] = resolved
                        any_changed = True
                        if attr_name in ("value", "max", "min", "placeholder"):
                            node.mark_dirty(DirtyFlags.PAINT)
                        elif attr_name == "class":
                            node.classes = {c for c in resolved.split() if c}
                            node.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
                        elif attr_name == "style":
                            node.inline_style = parse_inline_style(resolved)
                            node.mark_dirty(DirtyFlags.ALL)
                        else:
                            node.mark_dirty(DirtyFlags.LAYOUT | DirtyFlags.PAINT)

        return any_changed

    def step_transitions(self, dt: float) -> bool:
        """Advance CSS transitions and focused `<input>` caret blink by `dt` seconds."""
        if dt <= 0.0:
            return False
        paint_dirty, layout_dirty = step_node_transitions(self.root, dt)
        if layout_dirty:
            self.mark_dirty(DirtyFlags.LAYOUT | DirtyFlags.PAINT)
        elif paint_dirty:
            self.mark_dirty(DirtyFlags.PAINT)

        # Blink caret on focused `<input>` without dirtying every frame — only on phase flip
        fn = self.focused_node
        if fn is not None and fn.tag == "input" and fn.layout_visible:
            prev_phase = int(fn._caret_timer / 0.5) % 2
            fn._caret_timer += dt
            new_phase = int(fn._caret_timer / 0.5) % 2
            if new_phase != prev_phase:
                self.mark_dirty(DirtyFlags.PAINT)
                paint_dirty = True

        return paint_dirty or layout_dirty

    # ---- Focusable Traversal ----

    def focusable_elements(self) -> list[UIElement]:
        positive: list[tuple[int, int, UIElement]] = []
        zero: list[tuple[int, UIElement]] = []
        for idx, el in enumerate(self.root.walk()):
            if el.is_focusable:
                ti = el.tabindex or 0
                if ti > 0:
                    positive.append((ti, idx, el))
                else:
                    zero.append((idx, el))
        positive.sort(key=lambda t: (t[0], t[1]))
        return [t[2] for t in positive] + [t[1] for t in zero]

    # ---- IPC Summary ----

    def to_ipc_summary(self) -> dict[str, Any]:
        return {
            "doc_id": self.doc_id,
            "path": self.path,
            "z": self.z,
            "visible": bool(self.visible),
            "owner_pid": self.owner_pid,
            "coordinate_space": self.coordinate_space,
            "root": self.root.to_ipc_summary() if self.root is not None else None,
        }
