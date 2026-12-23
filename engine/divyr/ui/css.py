"""CSS subset parser, selector matcher, variables, shorthands, transitions, and style resolver."""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any

if TYPE_CHECKING:
    from .dom import UIElement

# Canonical tag aliases so `<div/>` <-> `<box/>` and `<span/>` <-> `<label/>` match interchangeably.
TAG_ALIASES: dict[str, str] = {
    "div": "box",
    "span": "label",
}

NAMED_COLORS: dict[str, tuple[int, int, int, int]] = {
    "transparent": (0, 0, 0, 0),
    "black": (0, 0, 0, 255),
    "white": (255, 255, 255, 255),
    "red": (255, 0, 0, 255),
    "green": (0, 128, 0, 255),
    "lime": (0, 255, 0, 255),
    "blue": (0, 0, 255, 255),
    "yellow": (255, 255, 0, 255),
    "cyan": (0, 255, 255, 255),
    "aqua": (0, 255, 255, 255),
    "magenta": (255, 0, 255, 255),
    "fuchsia": (255, 0, 255, 255),
    "gray": (128, 128, 128, 255),
    "grey": (128, 128, 128, 255),
    "darkgray": (169, 169, 169, 255),
    "darkgrey": (169, 169, 169, 255),
    "lightgray": (211, 211, 211, 255),
    "lightgrey": (211, 211, 211, 255),
    "silver": (192, 192, 192, 255),
    "orange": (255, 165, 0, 255),
    "purple": (128, 0, 128, 255),
    "pink": (255, 192, 203, 255),
    "brown": (165, 42, 42, 255),
    "navy": (0, 0, 128, 255),
    "teal": (0, 128, 128, 255),
    "olive": (128, 128, 0, 255),
    "maroon": (128, 0, 0, 255),
    "gold": (255, 215, 0, 255),
    "indigo": (75, 0, 130, 255),
    "coral": (255, 127, 80, 255),
    "crimson": (220, 20, 60, 255),
    "slateblue": (106, 90, 205, 255),
    "skyblue": (135, 206, 235, 255),
    "steelblue": (70, 130, 180, 255),
    "tomato": (255, 99, 71, 255),
}

# Properties that inherit from parent element when not explicitly specified.
INHERITED_PROPERTIES: frozenset[str] = frozenset(
    {
        "color",
        "font-family",
        "font-size",
        "text-align",
        "line-height",
        "white-space",
        "-divyr-antialias",
        "visibility",
        "pointer-events",
    }
)

# Properties whose change requires re-running layout (visual-only changes skip layout).
LAYOUT_PROPERTIES: frozenset[str] = frozenset(
    {
        "display",
        "position",
        "box-sizing",
        "top",
        "right",
        "bottom",
        "left",
        "width",
        "height",
        "min-width",
        "max-width",
        "min-height",
        "max-height",
        "flex-direction",
        "justify-content",
        "align-items",
        "align-self",
        "flex-grow",
        "flex-shrink",
        "flex-basis",
        "flex-wrap",
        "gap",
        "row-gap",
        "column-gap",
        "margin-top",
        "margin-right",
        "margin-bottom",
        "margin-left",
        "padding-top",
        "padding-right",
        "padding-bottom",
        "padding-left",
        "border-width",
        "font-family",
        "font-size",
        "line-height",
        "white-space",
        "overflow",
        "overflow-x",
        "overflow-y",
    }
)

# Animatable CSS property -> (ComputedStyle attr name, kind: "color" | "float" | "length")
ANIMATABLE_PROPERTIES: dict[str, tuple[str, str]] = {
    "background-color": ("background_color", "color"),
    "color": ("color", "color"),
    "border-color": ("border_color", "color"),
    "opacity": ("opacity", "float"),
    "border-radius": ("border_radius", "float"),
    "border-width": ("border_width", "float"),
    "width": ("width", "length"),
    "height": ("height", "length"),
    "top": ("top", "length"),
    "right": ("right", "length"),
    "bottom": ("bottom", "length"),
    "left": ("left", "length"),
    "padding-top": ("padding_top", "length"),
    "padding-right": ("padding_right", "length"),
    "padding-bottom": ("padding_bottom", "length"),
    "padding-left": ("padding_left", "length"),
    "margin-top": ("margin_top", "length"),
    "margin-right": ("margin_right", "length"),
    "margin-bottom": ("margin_bottom", "length"),
    "margin-left": ("margin_left", "length"),
}

_TRANSITION_SHORTHANDS: dict[str, tuple[str, ...]] = {
    "background": ("background-color",),
    "border": ("border-color", "border-width"),
    "padding": ("padding-top", "padding-right", "padding-bottom", "padding-left"),
    "margin": ("margin-top", "margin-right", "margin-bottom", "margin-left"),
}


def canonical_tag(tag: str) -> str:
    low = tag.strip().lower()
    return TAG_ALIASES.get(low, low)


@dataclass(frozen=True, slots=True)
class Length:
    """CSS length / dimension supporting `px`, `%`, `vw`, `vh`, `auto`, `none`."""

    value: float = 0.0
    unit: str = "auto"  # "px", "%", "vw", "vh", "auto", "none"

    @property
    def is_auto(self) -> bool:
        return self.unit == "auto"

    @property
    def is_none(self) -> bool:
        return self.unit == "none"

    @property
    def is_definite(self) -> bool:
        return self.unit in ("px", "%", "vw", "vh")

    def resolve(
        self,
        parent_size: float,
        vw: float,
        vh: float,
        auto_default: float | None = None,
    ) -> float | None:
        if self.unit == "px":
            return self.value
        if self.unit == "%":
            return parent_size * (self.value / 100.0)
        if self.unit == "vw":
            return vw * (self.value / 100.0)
        if self.unit == "vh":
            return vh * (self.value / 100.0)
        return auto_default

    def resolve_or_zero(self, parent_size: float, vw: float, vh: float) -> float:
        res = self.resolve(parent_size, vw, vh, 0.0)
        return 0.0 if res is None else res

    def to_css(self) -> str:
        if self.unit in ("auto", "none"):
            return self.unit
        if self.value == int(self.value):
            return f"{int(self.value)}{self.unit}"
        return f"{self.value:g}{self.unit}"


LENGTH_AUTO = Length(0.0, "auto")
LENGTH_NONE = Length(0.0, "none")
LENGTH_ZERO = Length(0.0, "px")

_LENGTH_RE = re.compile(r"^\s*([+-]?(?:\d+\.?\d*|\.\d+))\s*(px|%|vw|vh|em|rem)?\s*$", re.IGNORECASE)


def parse_length(raw: str, *, allow_none: bool = False, default: Length = LENGTH_AUTO) -> Length:
    s = raw.strip().lower()
    if not s:
        return default
    if s == "auto":
        return LENGTH_AUTO
    if s == "none":
        return LENGTH_NONE if allow_none else LENGTH_AUTO
    m = _LENGTH_RE.match(s)
    if not m:
        return default
    val = float(m.group(1))
    unit = (m.group(2) or "px").lower()
    if unit in ("em", "rem"):
        val *= 16.0
        unit = "px"
    return Length(val, unit)


_RGB_RE = re.compile(
    r"^rgba?\(\s*([+-]?\d*\.?\d+)\s*[,\s]\s*([+-]?\d*\.?\d+)\s*[,\s]\s*([+-]?\d*\.?\d+)"
    r"(?:\s*[,/]\s*([+-]?\d*\.?\d+)%?)?\s*\)$",
    re.IGNORECASE,
)


def parse_color(raw: str) -> tuple[int, int, int, int] | None:
    """Parse CSS color (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, named)."""
    s = raw.strip().lower()
    if not s:
        return None
    if s in NAMED_COLORS:
        return NAMED_COLORS[s]
    if s.startswith("#"):
        hex_part = s[1:]
        try:
            if len(hex_part) == 3:
                r = int(hex_part[0] * 2, 16)
                g = int(hex_part[1] * 2, 16)
                b = int(hex_part[2] * 2, 16)
                return (r, g, b, 255)
            if len(hex_part) == 4:
                r = int(hex_part[0] * 2, 16)
                g = int(hex_part[1] * 2, 16)
                b = int(hex_part[2] * 2, 16)
                a = int(hex_part[3] * 2, 16)
                return (r, g, b, a)
            if len(hex_part) == 6:
                r = int(hex_part[0:2], 16)
                g = int(hex_part[2:4], 16)
                b = int(hex_part[4:6], 16)
                return (r, g, b, 255)
            if len(hex_part) == 8:
                r = int(hex_part[0:2], 16)
                g = int(hex_part[2:4], 16)
                b = int(hex_part[4:6], 16)
                a = int(hex_part[6:8], 16)
                return (r, g, b, a)
        except ValueError:
            return None
        return None
    m = _RGB_RE.match(s)
    if m:
        r = max(0, min(255, round(float(m.group(1)))))
        g = max(0, min(255, round(float(m.group(2)))))
        b = max(0, min(255, round(float(m.group(3)))))
        if m.group(4) is None:
            a = 255
        else:
            raw_a = float(m.group(4))
            if s.endswith("%)"):
                a = max(0, min(255, round(raw_a * 2.55)))
            elif raw_a <= 1.0:
                a = max(0, min(255, round(raw_a * 255.0)))
            else:
                a = max(0, min(255, round(raw_a)))
        return (r, g, b, a)
    return None


def color_to_css(c: tuple[int, int, int, int] | None) -> str:
    if c is None:
        return "transparent"
    r, g, b, a = c
    if a == 0:
        return "transparent"
    if a == 255:
        return f"#{r:02x}{g:02x}{b:02x}"
    return f"#{r:02x}{g:02x}{b:02x}{a:02x}"


@dataclass(frozen=True, slots=True)
class ImageRef:
    """Parsed image reference from `url(...)`, `fpg(name, key)`, or a raw path."""

    kind: str  # "url" or "fpg"
    source: str
    key: str | int | None = None


_FPG_RE = re.compile(r"^fpg\(\s*(.+?)\s*,\s*(.+?)\s*\)$", re.IGNORECASE)
_URL_RE = re.compile(r"^url\(\s*(.+?)\s*\)$", re.IGNORECASE)


def _unquote(s: str) -> str:
    s = s.strip()
    if len(s) >= 2 and ((s[0] == '"' and s[-1] == '"') or (s[0] == "'" and s[-1] == "'")):
        return s[1:-1]
    return s


def parse_image_ref(raw: str) -> ImageRef | None:
    s = raw.strip()
    if not s or s.lower() == "none":
        return None
    m = _FPG_RE.match(s)
    if m:
        fpg_arg = _unquote(m.group(1))
        key_raw = m.group(2).strip()
        if (key_raw.startswith('"') and key_raw.endswith('"')) or (
            key_raw.startswith("'") and key_raw.endswith("'")
        ):
            key: str | int = _unquote(key_raw)
        else:
            try:
                key = int(key_raw)
            except ValueError:
                key = _unquote(key_raw)
        return ImageRef(kind="fpg", source=fpg_arg, key=key)
    m = _URL_RE.match(s)
    if m:
        return ImageRef(kind="url", source=_unquote(m.group(1)))
    return ImageRef(kind="url", source=_unquote(s))


def parse_slice_insets(raw: str) -> tuple[int, int, int, int] | None:
    """Parse 1-4 integer slice values (`background-slice` / `border-image-slice`)."""
    s = raw.strip().lower()
    if not s or s == "none":
        return None
    parts = [p.rstrip("px%") for p in s.split() if p.strip()]
    vals: list[int] = []
    for p in parts:
        try:
            vals.append(max(0, round(float(p))))
        except ValueError:
            return None
    if len(vals) == 1:
        return (vals[0], vals[0], vals[0], vals[0])
    if len(vals) == 2:
        return (vals[0], vals[1], vals[0], vals[1])
    if len(vals) == 3:
        return (vals[0], vals[1], vals[2], vals[1])
    if len(vals) >= 4:
        return (vals[0], vals[1], vals[2], vals[3])
    return None


# ---- CSS Transitions ----

@dataclass(frozen=True, slots=True)
class TransitionSpec:
    """Single parsed `transition` rule: property, duration in seconds, and easing."""

    prop: str
    duration: float
    easing: str = "ease"


@dataclass(slots=True)
class ActiveTransition:
    """Runtime state of an in-flight CSS property transition."""

    prop: str
    attr_name: str
    kind: str  # "color" | "float" | "length"
    start_val: Any
    end_val: Any
    duration: float
    easing: str
    elapsed: float = 0.0


_DURATION_RE = re.compile(r"^([+-]?(?:\d+\.?\d*|\.\d+))\s*(ms|s)$", re.IGNORECASE)
_VALID_EASINGS: frozenset[str] = frozenset({"linear", "ease", "ease-in", "ease-out", "ease-in-out"})


def _parse_duration(token: str) -> float | None:
    m = _DURATION_RE.match(token.strip())
    if not m:
        return None
    val = max(0.0, float(m.group(1)))
    unit = m.group(2).lower()
    return val / 1000.0 if unit == "ms" else val


def parse_transitions(raw: str) -> tuple[TransitionSpec, ...]:
    """Parse `transition: <prop> <duration> [<easing>], ...`."""
    s = raw.strip().lower()
    if not s or s == "none":
        return ()
    specs: list[TransitionSpec] = []
    for chunk in s.split(","):
        tokens = [t for t in chunk.strip().split() if t]
        if not tokens:
            continue
        prop = "all"
        duration: float | None = None
        easing = "ease"
        for tok in tokens:
            dur = _parse_duration(tok)
            if dur is not None:
                if duration is None:
                    duration = dur
            elif tok in _VALID_EASINGS:
                easing = tok
            elif tok != "none":
                prop = tok
        if duration is not None and duration > 0.0:
            specs.append(TransitionSpec(prop=prop, duration=duration, easing=easing))
    return tuple(specs)


def evaluate_easing(easing: str, t: float) -> float:
    """Evaluate easing curve for normalized time `t` in `[0.0, 1.0]`."""
    t = max(0.0, min(1.0, float(t)))
    if easing == "linear":
        return t
    if easing == "ease-in":
        return t * t
    if easing == "ease-out":
        inv = 1.0 - t
        return 1.0 - inv * inv
    if easing == "ease-in-out":
        return t * t * (3.0 - 2.0 * t)
    # Default "ease": fast start, smooth deceleration
    return 1.0 - (1.0 - t) ** 2.4


def interpolate_value(kind: str, start_val: Any, end_val: Any, k: float) -> Any:
    """Interpolate between `start_val` and `end_val` at eased factor `k` in `[0, 1]`."""
    if k <= 0.0:
        return start_val
    if k >= 1.0:
        return end_val
    if kind == "color":
        return (
            max(0, min(255, round(start_val[0] + (end_val[0] - start_val[0]) * k))),
            max(0, min(255, round(start_val[1] + (end_val[1] - start_val[1]) * k))),
            max(0, min(255, round(start_val[2] + (end_val[2] - start_val[2]) * k))),
            max(0, min(255, round(start_val[3] + (end_val[3] - start_val[3]) * k))),
        )
    if kind == "float":
        return float(start_val) + (float(end_val) - float(start_val)) * k
    if kind == "length":
        if (
            isinstance(start_val, Length)
            and isinstance(end_val, Length)
            and start_val.is_definite
            and end_val.is_definite
            and start_val.unit == end_val.unit
        ):
            return Length(start_val.value + (end_val.value - start_val.value) * k, end_val.unit)
        return end_val
    return end_val


def _transition_spec_for_prop(
    specs: tuple[TransitionSpec, ...],
    prop: str,
) -> TransitionSpec | None:
    matched: TransitionSpec | None = None
    for spec in specs:
        if (
            spec.prop in ("all", prop)
            or (spec.prop in _TRANSITION_SHORTHANDS and prop in _TRANSITION_SHORTHANDS[spec.prop])
        ):
            matched = spec
    return matched


@dataclass
class ComputedStyle:
    """Resolved CSS properties for a `UIElement` (or `::fill` / `::thumb` pseudo-element)."""

    display: str = "flex"  # "flex" | "none"
    position: str = "relative"  # "relative" | "absolute"
    box_sizing: str = "border-box"  # "border-box" | "content-box"

    top: Length = LENGTH_AUTO
    right: Length = LENGTH_AUTO
    bottom: Length = LENGTH_AUTO
    left: Length = LENGTH_AUTO

    width: Length = LENGTH_AUTO
    height: Length = LENGTH_AUTO
    min_width: Length = LENGTH_AUTO
    max_width: Length = LENGTH_NONE
    min_height: Length = LENGTH_AUTO
    max_height: Length = LENGTH_NONE

    flex_direction: str = "row"
    justify_content: str = "flex-start"
    align_items: str = "stretch"
    align_self: str = "auto"
    flex_grow: float = 0.0
    flex_shrink: float = 1.0
    flex_basis: Length = LENGTH_AUTO
    flex_wrap: str = "nowrap"

    row_gap: Length = LENGTH_ZERO
    column_gap: Length = LENGTH_ZERO

    margin_top: Length = LENGTH_ZERO
    margin_right: Length = LENGTH_ZERO
    margin_bottom: Length = LENGTH_ZERO
    margin_left: Length = LENGTH_ZERO

    padding_top: Length = LENGTH_ZERO
    padding_right: Length = LENGTH_ZERO
    padding_bottom: Length = LENGTH_ZERO
    padding_left: Length = LENGTH_ZERO

    border_width: float = 0.0
    border_color: tuple[int, int, int, int] = (0, 0, 0, 0)
    border_radius: float = 0.0

    background_color: tuple[int, int, int, int] = (0, 0, 0, 0)
    background_image: ImageRef | None = None
    background_slice: tuple[int, int, int, int] | None = None

    color: tuple[int, int, int, int] = (248, 250, 252, 255)
    font_family: str | None = None
    font_size: Length = field(default_factory=lambda: Length(16.0, "px"))
    text_align: str = "left"
    line_height: float = 1.25
    line_height_px: float | None = None
    white_space: str = "normal"
    antialias: bool = True

    opacity: float = 1.0
    visibility: str = "visible"
    overflow: str = "visible"  # "visible" | "hidden" | "scroll" | "auto"
    overflow_x: str = "visible"
    overflow_y: str = "visible"
    pointer_events: str = "auto"
    pointer_events_explicit: bool = False
    z_index: int = 0

    transitions: tuple[TransitionSpec, ...] = ()
    custom_vars: dict[str, str] = field(default_factory=dict)

    def layout_signature(self) -> tuple[Any, ...]:
        """Tuple of all layout-affecting fields for dirty-flag diffing."""
        return (
            self.display,
            self.position,
            self.box_sizing,
            self.top,
            self.right,
            self.bottom,
            self.left,
            self.width,
            self.height,
            self.min_width,
            self.max_width,
            self.min_height,
            self.max_height,
            self.flex_direction,
            self.justify_content,
            self.align_items,
            self.align_self,
            self.flex_grow,
            self.flex_shrink,
            self.flex_basis,
            self.flex_wrap,
            self.row_gap,
            self.column_gap,
            self.margin_top,
            self.margin_right,
            self.margin_bottom,
            self.margin_left,
            self.padding_top,
            self.padding_right,
            self.padding_bottom,
            self.padding_left,
            self.border_width,
            self.font_family,
            self.font_size,
            self.line_height,
            self.line_height_px,
            self.white_space,
            self.overflow,
            self.overflow_x,
            self.overflow_y,
        )

    def to_css_dict(self) -> dict[str, str]:
        """Serialize computed style as flat string-to-string dict for IPC `get_ui_node_detail`."""
        out: dict[str, str] = {
            "display": self.display,
            "position": self.position,
            "width": self.width.to_css(),
            "height": self.height.to_css(),
            "flex-direction": self.flex_direction,
            "justify-content": self.justify_content,
            "align-items": self.align_items,
            "align-self": self.align_self,
            "flex-grow": f"{self.flex_grow:g}",
            "flex-shrink": f"{self.flex_shrink:g}",
            "flex-basis": self.flex_basis.to_css(),
            "flex-wrap": self.flex_wrap,
            "gap": f"{self.row_gap.to_css()} {self.column_gap.to_css()}",
            "margin": (
                f"{self.margin_top.to_css()} {self.margin_right.to_css()} "
                f"{self.margin_bottom.to_css()} {self.margin_left.to_css()}"
            ),
            "padding": (
                f"{self.padding_top.to_css()} {self.padding_right.to_css()} "
                f"{self.padding_bottom.to_css()} {self.padding_left.to_css()}"
            ),
            "border-width": f"{self.border_width:g}px",
            "border-color": color_to_css(self.border_color),
            "border-radius": f"{self.border_radius:g}px",
            "background-color": color_to_css(self.background_color),
            "color": color_to_css(self.color),
            "font-size": self.font_size.to_css(),
            "text-align": self.text_align,
            "white-space": self.white_space,
            "-divyr-antialias": "true" if self.antialias else "false",
            "opacity": f"{self.opacity:g}",
            "visibility": self.visibility,
            "overflow": self.overflow,
            "pointer-events": self.pointer_events,
            "z-index": str(self.z_index),
        }
        if self.overflow_x != self.overflow:
            out["overflow-x"] = self.overflow_x
        if self.overflow_y != self.overflow:
            out["overflow-y"] = self.overflow_y
        if self.font_family:
            out["font-family"] = self.font_family
        if self.background_image is not None:
            if self.background_image.kind == "fpg":
                out["background-image"] = (
                    f'fpg("{self.background_image.source}", "{self.background_image.key}")'
                )
            else:
                out["background-image"] = f'url("{self.background_image.source}")'
        if self.background_slice is not None:
            out["background-slice"] = " ".join(str(v) for v in self.background_slice)
        if self.transitions:
            out["transition"] = ", ".join(
                f"{tr.prop} {tr.duration:g}s {tr.easing}" for tr in self.transitions
            )
        for edge in ("top", "right", "bottom", "left"):
            val: Length = getattr(self, edge)
            if not val.is_auto:
                out[edge] = val.to_css()
        return out


# ---- Selectors ----

@dataclass(frozen=True, slots=True)
class SimpleSelector:
    """Single compound selector segment (e.g. `button.primary#ok:hover::fill`)."""

    tag: str | None = None
    id: str | None = None
    classes: tuple[str, ...] = ()
    pseudo_classes: tuple[str, ...] = ()
    pseudo_element: str | None = None

    @property
    def specificity(self) -> tuple[int, int, int]:
        id_c = 1 if self.id else 0
        cls_c = len(self.classes) + len(self.pseudo_classes)
        tag_c = (1 if self.tag and self.tag != "*" else 0) + (1 if self.pseudo_element else 0)
        return (id_c, cls_c, tag_c)


@dataclass(frozen=True, slots=True)
class ComplexSelector:
    """Chain of `SimpleSelector` segments joined by combinators (`' '` descendant or `'>'` child)."""

    parts: tuple[SimpleSelector, ...]
    combinators: tuple[str, ...]
    specificity: tuple[int, int, int]
    pseudo_element: str | None = None


_SIMPLE_TOKEN_RE = re.compile(
    r"(::[a-zA-Z0-9_-]+|:[a-zA-Z0-9_-]+|#[a-zA-Z0-9_-]+|\.[a-zA-Z0-9_-]+|\*|[a-zA-Z][a-zA-Z0-9_-]*)"
)


def _parse_simple_selector(token: str) -> SimpleSelector | None:
    token = token.strip()
    if not token:
        return None
    tag: str | None = None
    sel_id: str | None = None
    classes: list[str] = []
    pseudos: list[str] = []
    pseudo_el: str | None = None

    pos = 0
    for m in _SIMPLE_TOKEN_RE.finditer(token):
        if m.start() != pos:
            return None
        pos = m.end()
        part = m.group(1)
        if part.startswith("::"):
            pseudo_el = part[2:].lower()
        elif part.startswith(":"):
            pseudos.append(part[1:].lower())
        elif part.startswith("#"):
            sel_id = part[1:]
        elif part.startswith("."):
            classes.append(part[1:])
        elif part == "*":
            tag = "*"
        else:
            tag = canonical_tag(part)

    if pos != len(token):
        return None
    return SimpleSelector(
        tag=tag,
        id=sel_id,
        classes=tuple(classes),
        pseudo_classes=tuple(pseudos),
        pseudo_element=pseudo_el,
    )


def parse_selector(raw: str) -> ComplexSelector | None:
    """Parse a single selector (no commas) supporting `#id`, `.class`, `tag`, compound, `A B`, `A > B`."""
    s = re.sub(r"\s*>\s*", " > ", raw.strip())
    if not s:
        return None
    tokens = s.split()
    parts: list[SimpleSelector] = []
    combinators: list[str] = []

    expect_part = True
    for tok in tokens:
        if tok == ">":
            if expect_part or not parts:
                return None
            combinators.append(">")
            expect_part = True
        else:
            if not expect_part:
                combinators.append(" ")
            simple = _parse_simple_selector(tok)
            if simple is None:
                return None
            parts.append(simple)
            expect_part = False

    if not parts or len(combinators) != len(parts) - 1:
        return None

    spec_a = sum(p.specificity[0] for p in parts)
    spec_b = sum(p.specificity[1] for p in parts)
    spec_c = sum(p.specificity[2] for p in parts)
    pseudo_el = parts[-1].pseudo_element
    return ComplexSelector(
        parts=tuple(parts),
        combinators=tuple(combinators),
        specificity=(spec_a, spec_b, spec_c),
        pseudo_element=pseudo_el,
    )


def parse_selector_list(raw: str) -> list[ComplexSelector]:
    result: list[ComplexSelector] = []
    for chunk in raw.split(","):
        sel = parse_selector(chunk)
        if sel is not None:
            result.append(sel)
    return result


def match_simple_selector(
    el: UIElement,
    sel: SimpleSelector,
    *,
    ignore_pseudo_element: bool = False,
) -> bool:
    if sel.tag is not None and sel.tag != "*" and canonical_tag(el.tag) != sel.tag:
        return False
    if sel.id is not None and el.id != sel.id:
        return False
    if sel.classes:
        for c in sel.classes:
            if c not in el.classes:
                return False
    if sel.pseudo_classes:
        for pc in sel.pseudo_classes:
            if pc == "root":
                if el.parent is not None:
                    return False
            elif pc == "hover":
                if not el.hovered:
                    return False
            elif pc == "active":
                if not el.active:
                    return False
            elif pc == "focus":
                if not el.focused:
                    return False
            elif pc == "disabled":
                if not el.disabled:
                    return False
            elif pc == "enabled":
                if el.disabled:
                    return False
            else:
                return False
    return not (not ignore_pseudo_element and sel.pseudo_element is not None)


def match_selector(
    el: UIElement,
    selector: ComplexSelector | str,
    *,
    pseudo_element: str | None = None,
) -> bool:
    """Return True if `el` matches `selector` (optionally for a given `pseudo_element`)."""
    if isinstance(selector, str):
        parsed = parse_selector(selector)
        if parsed is None:
            return False
        selector = parsed

    if selector.pseudo_element != pseudo_element:
        return False

    idx = len(selector.parts) - 1
    if not match_simple_selector(el, selector.parts[idx], ignore_pseudo_element=True):
        return False

    return _match_ancestors(el, selector, idx - 1)


def _match_ancestors(el: UIElement, selector: ComplexSelector, idx: int) -> bool:
    if idx < 0:
        return True
    comb = selector.combinators[idx]
    target_sel = selector.parts[idx]
    if comb == ">":
        parent = el.parent
        if parent is None:
            return False
        if not match_simple_selector(parent, target_sel, ignore_pseudo_element=True):
            return False
        return _match_ancestors(parent, selector, idx - 1)
    cur = el.parent
    while cur is not None:
        if match_simple_selector(cur, target_sel, ignore_pseudo_element=True) and _match_ancestors(
            cur, selector, idx - 1
        ):
            return True
        cur = cur.parent
    return False


# ---- CSS Rules & Stylesheet Parser ----

@dataclass(slots=True)
class CSSRule:
    selector: ComplexSelector
    declarations: dict[str, str]
    order: int


class StyleSheet:
    """Parsed `.dcss` stylesheet with rule indexing by `#id`, `.class`, `tag`, and universal."""

    def __init__(self, rules: list[CSSRule] | None = None, source_path: str | None = None) -> None:
        self.rules: list[CSSRule] = rules or []
        self.source_path: str | None = source_path
        self.by_id: dict[str, list[CSSRule]] = {}
        self.by_class: dict[str, list[CSSRule]] = {}
        self.by_tag: dict[str, list[CSSRule]] = {}
        self.universal: list[CSSRule] = []
        self._rebuild_index()

    def _rebuild_index(self) -> None:
        self.by_id.clear()
        self.by_class.clear()
        self.by_tag.clear()
        self.universal.clear()
        for rule in self.rules:
            right = rule.selector.parts[-1]
            if right.id:
                self.by_id.setdefault(right.id, []).append(rule)
            elif right.classes:
                self.by_class.setdefault(right.classes[0], []).append(rule)
            elif right.tag and right.tag != "*":
                self.by_tag.setdefault(right.tag, []).append(rule)
            else:
                self.universal.append(rule)

    def candidate_rules(self, el: UIElement) -> list[CSSRule]:
        seen: set[int] = set()
        out: list[CSSRule] = []

        def _add(bucket: list[CSSRule] | None) -> None:
            if not bucket:
                return
            for r in bucket:
                if r.order not in seen:
                    seen.add(r.order)
                    out.append(r)

        if el.id:
            _add(self.by_id.get(el.id))
        for cls in el.classes:
            _add(self.by_class.get(cls))
        _add(self.by_tag.get(canonical_tag(el.tag)))
        _add(self.universal)
        return out


_COMMENT_RE = re.compile(r"/\*.*?\*/", re.DOTALL)


def _split_css_values(val: str) -> list[str]:
    tokens: list[str] = []
    buf: list[str] = []
    depth = 0
    quote: str | None = None
    for ch in val.strip():
        if quote is not None:
            buf.append(ch)
            if ch == quote:
                quote = None
        elif ch in ('"', "'"):
            quote = ch
            buf.append(ch)
        elif ch == "(":
            depth += 1
            buf.append(ch)
        elif ch == ")":
            depth = max(0, depth - 1)
            buf.append(ch)
        elif ch.isspace() and depth == 0:
            if buf:
                tokens.append("".join(buf))
                buf.clear()
        else:
            buf.append(ch)
    if buf:
        tokens.append("".join(buf))
    return tokens


def _split_declarations(body: str) -> list[tuple[str, str]]:
    decls: list[tuple[str, str]] = []
    buf: list[str] = []
    depth = 0
    quote: str | None = None

    def _flush() -> None:
        item = "".join(buf).strip()
        buf.clear()
        if not item:
            return
        colon = item.find(":")
        if colon <= 0:
            return
        prop = item[:colon].strip()
        val = item[colon + 1 :].strip()
        if not prop.startswith("--"):
            prop = prop.lower()
        if val.lower().endswith("!important"):
            val = val[:-10].strip()
        if prop and val:
            decls.append((prop, val))

    for ch in body:
        if quote is not None:
            buf.append(ch)
            if ch == quote:
                quote = None
        elif ch in ('"', "'"):
            quote = ch
            buf.append(ch)
        elif ch == "(":
            depth += 1
            buf.append(ch)
        elif ch == ")":
            depth = max(0, depth - 1)
            buf.append(ch)
        elif ch == ";" and depth == 0:
            _flush()
        else:
            buf.append(ch)
    _flush()
    return decls


def parse_inline_style(raw: str) -> dict[str, str]:
    if not raw or not raw.strip():
        return {}
    cleaned = _COMMENT_RE.sub("", raw)
    return dict(_split_declarations(cleaned))


def parse_stylesheet(css_text: str, source_path: str | None = None) -> StyleSheet:
    cleaned = _COMMENT_RE.sub("", css_text)
    rules: list[CSSRule] = []
    order = 0

    i = 0
    n = len(cleaned)
    while i < n:
        while i < n and cleaned[i].isspace():
            i += 1
        if i >= n:
            break

        if cleaned[i] == "@":
            semi = cleaned.find(";", i)
            brace = cleaned.find("{", i)
            if semi != -1 and (brace == -1 or semi < brace):
                i = semi + 1
                continue
            if brace != -1:
                depth = 1
                j = brace + 1
                while j < n and depth > 0:
                    if cleaned[j] == "{":
                        depth += 1
                    elif cleaned[j] == "}":
                        depth -= 1
                    j += 1
                i = j
                continue
            break

        brace_open = cleaned.find("{", i)
        if brace_open == -1:
            break
        sel_text = cleaned[i:brace_open].strip()

        j = brace_open + 1
        depth = 1
        quote: str | None = None
        while j < n and depth > 0:
            ch = cleaned[j]
            if quote is not None:
                if ch == quote:
                    quote = None
            elif ch in ('"', "'"):
                quote = ch
            elif ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
            j += 1

        body = cleaned[brace_open + 1 : j - 1] if depth == 0 else cleaned[brace_open + 1 :]
        i = j

        decls = dict(_split_declarations(body))
        if not decls:
            continue

        for sel in parse_selector_list(sel_text):
            rules.append(CSSRule(selector=sel, declarations=decls, order=order))
            order += 1

    return StyleSheet(rules=rules, source_path=source_path)


# ---- Variable Substitution & Shorthand Expansion ----

_VAR_RE = re.compile(r"var\(\s*(--[a-zA-Z0-9_-]+)\s*(?:,\s*([^)]+?)\s*)?\)")


def resolve_css_vars(value: str, custom_vars: dict[str, str], _depth: int = 0) -> str:
    if "var(" not in value or _depth > 8:
        return value

    def _repl(m: re.Match[str]) -> str:
        name = m.group(1)
        fallback = m.group(2)
        if name in custom_vars:
            return resolve_css_vars(custom_vars[name], custom_vars, _depth + 1)
        if fallback is not None:
            return resolve_css_vars(fallback.strip(), custom_vars, _depth + 1)
        return m.group(0)

    resolved = _VAR_RE.sub(_repl, value)
    if resolved != value and "var(" in resolved:
        return resolve_css_vars(resolved, custom_vars, _depth + 1)
    return resolved


def expand_shorthand(prop: str, val: str) -> dict[str, str]:
    if prop in ("margin", "padding"):
        parts = _split_css_values(val)
        if len(parts) == 1:
            t = r = b = l = parts[0]
        elif len(parts) == 2:
            t = b = parts[0]
            r = l = parts[1]
        elif len(parts) == 3:
            t, r, b, l = parts[0], parts[1], parts[2], parts[1]
        elif len(parts) >= 4:
            t, r, b, l = parts[0], parts[1], parts[2], parts[3]
        else:
            return {}
        return {
            f"{prop}-top": t,
            f"{prop}-right": r,
            f"{prop}-bottom": b,
            f"{prop}-left": l,
        }

    if prop == "gap":
        parts = _split_css_values(val)
        if len(parts) == 1:
            return {"row-gap": parts[0], "column-gap": parts[0]}
        if len(parts) >= 2:
            return {"row-gap": parts[0], "column-gap": parts[1]}
        return {}

    if prop == "border":
        low = val.strip().lower()
        if low in ("none", "0"):
            return {"border-width": "0px", "border-color": "transparent"}
        parts = _split_css_values(val)
        out: dict[str, str] = {}
        for p in parts:
            pl = p.lower()
            if pl in ("solid", "dashed", "dotted", "double", "groove", "ridge", "inset", "outset"):
                continue
            if parse_color(p) is not None:
                out["border-color"] = p
            elif _LENGTH_RE.match(p):
                out["border-width"] = p
        return out

    if prop == "background":
        parts = _split_css_values(val)
        out = {}
        for p in parts:
            pl = p.lower()
            if pl.startswith(("url(", "fpg(")):
                out["background-image"] = p
            elif pl == "none":
                out["background-image"] = "none"
                out["background-color"] = "transparent"
            elif parse_color(p) is not None:
                out["background-color"] = p
        if not out and parse_color(val) is not None:
            out["background-color"] = val
        return out

    if prop == "border-image-slice":
        return {"background-slice": val}

    if prop == "flex":
        low = val.strip().lower()
        if low == "none":
            return {"flex-grow": "0", "flex-shrink": "0", "flex-basis": "auto"}
        if low == "auto":
            return {"flex-grow": "1", "flex-shrink": "1", "flex-basis": "auto"}
        parts = _split_css_values(val)
        if len(parts) == 1:
            p0 = parts[0]
            try:
                float(p0)
                return {"flex-grow": p0, "flex-shrink": "1", "flex-basis": "0px"}
            except ValueError:
                return {"flex-grow": "1", "flex-shrink": "1", "flex-basis": p0}
        if len(parts) == 2:
            p0, p1 = parts[0], parts[1]
            try:
                float(p1)
                return {"flex-grow": p0, "flex-shrink": p1, "flex-basis": "0px"}
            except ValueError:
                return {"flex-grow": p0, "flex-shrink": "1", "flex-basis": p1}
        if len(parts) >= 3:
            return {"flex-grow": parts[0], "flex-shrink": parts[1], "flex-basis": parts[2]}
        return {}

    return {prop: val}


# ---- User-Agent Default Styles & Style Resolution ----

def _make_base_style(tag: str, parent_style: ComputedStyle | None) -> ComputedStyle:
    style = ComputedStyle()
    ctag = canonical_tag(tag)

    if parent_style is not None:
        style.color = parent_style.color
        style.font_family = parent_style.font_family
        style.font_size = parent_style.font_size
        style.text_align = parent_style.text_align
        style.line_height = parent_style.line_height
        style.line_height_px = parent_style.line_height_px
        style.white_space = parent_style.white_space
        style.antialias = parent_style.antialias
        style.visibility = parent_style.visibility
        style.custom_vars = dict(parent_style.custom_vars)
        if parent_style.pointer_events_explicit:
            style.pointer_events = parent_style.pointer_events
            style.pointer_events_explicit = True
        else:
            style.pointer_events = "auto"

    if ctag == "ui":
        style.width = Length(100.0, "%")
        style.height = Length(100.0, "%")
        style.flex_direction = "column"
        style.pointer_events = "none"
        style.pointer_events_explicit = False
    elif ctag == "button":
        style.text_align = "center"
        style.align_items = "center"
        style.justify_content = "center"
        style.padding_top = Length(4.0, "px")
        style.padding_bottom = Length(4.0, "px")
        style.padding_left = Length(8.0, "px")
        style.padding_right = Length(8.0, "px")
    elif ctag == "input":
        style.background_color = (28, 34, 51, 255)
        style.border_width = 1.0
        style.border_color = (51, 65, 85, 255)
        style.border_radius = 4.0
        style.padding_top = Length(4.0, "px")
        style.padding_bottom = Length(4.0, "px")
        style.padding_left = Length(8.0, "px")
        style.padding_right = Length(8.0, "px")
        style.overflow = "hidden"
        style.overflow_x = "hidden"
        style.overflow_y = "hidden"
        style.white_space = "nowrap"
        style.text_align = "left"
        style.pointer_events = "auto"
    elif ctag == "slider":
        style.background_color = (30, 41, 59, 255)
        style.border_radius = 4.0
        style.height = Length(14.0, "px")
        style.pointer_events = "auto"
    elif ctag == "scroll":
        style.flex_direction = "column"
        style.overflow = "scroll"
        style.overflow_x = "hidden"
        style.overflow_y = "scroll"
        style.pointer_events = "auto"
    elif ctag == "progress":
        style.overflow = "hidden"
        style.overflow_x = "hidden"
        style.overflow_y = "hidden"

    return style


def _apply_declarations(
    style: ComputedStyle,
    raw_decls: dict[str, str],
    custom_vars: dict[str, str],
) -> None:
    for k, v in raw_decls.items():
        if k.startswith("--"):
            custom_vars[k] = resolve_css_vars(v, custom_vars)
    style.custom_vars = custom_vars

    expanded: dict[str, str] = {}
    for k, v in raw_decls.items():
        if k.startswith("--"):
            continue
        resolved = resolve_css_vars(v, custom_vars).strip()
        expanded.update(expand_shorthand(k, resolved))

    for prop, val in expanded.items():
        low = val.lower()
        if prop == "display":
            if low in ("flex", "none", "block", "inline", "inline-flex"):
                style.display = "none" if low == "none" else "flex"
        elif prop == "position":
            if low in ("relative", "absolute", "static"):
                style.position = "absolute" if low == "absolute" else "relative"
        elif prop == "box-sizing":
            if low in ("border-box", "content-box"):
                style.box_sizing = low
        elif prop == "top":
            style.top = parse_length(val)
        elif prop == "right":
            style.right = parse_length(val)
        elif prop == "bottom":
            style.bottom = parse_length(val)
        elif prop == "left":
            style.left = parse_length(val)
        elif prop == "width":
            style.width = parse_length(val)
        elif prop == "height":
            style.height = parse_length(val)
        elif prop == "min-width":
            style.min_width = parse_length(val)
        elif prop == "max-width":
            style.max_width = parse_length(val, allow_none=True, default=LENGTH_NONE)
        elif prop == "min-height":
            style.min_height = parse_length(val)
        elif prop == "max-height":
            style.max_height = parse_length(val, allow_none=True, default=LENGTH_NONE)
        elif prop == "flex-direction":
            if low in ("row", "column", "row-reverse", "column-reverse"):
                style.flex_direction = low
        elif prop == "justify-content":
            if low in (
                "flex-start",
                "start",
                "center",
                "flex-end",
                "end",
                "space-between",
                "space-around",
                "space-evenly",
            ):
                if low == "start":
                    low = "flex-start"
                elif low == "end":
                    low = "flex-end"
                style.justify_content = low
        elif prop == "align-items":
            if low in ("stretch", "flex-start", "start", "center", "flex-end", "end"):
                if low == "start":
                    low = "flex-start"
                elif low == "end":
                    low = "flex-end"
                style.align_items = low
        elif prop == "align-self":
            if low in ("auto", "stretch", "flex-start", "start", "center", "flex-end", "end"):
                if low == "start":
                    low = "flex-start"
                elif low == "end":
                    low = "flex-end"
                style.align_self = low
        elif prop == "flex-grow":
            try:
                style.flex_grow = max(0.0, float(val))
            except ValueError:
                pass
        elif prop == "flex-shrink":
            try:
                style.flex_shrink = max(0.0, float(val))
            except ValueError:
                pass
        elif prop == "flex-basis":
            style.flex_basis = parse_length(val)
        elif prop == "flex-wrap":
            if low in ("nowrap", "wrap", "wrap-reverse"):
                style.flex_wrap = "wrap" if low != "nowrap" else "nowrap"
        elif prop == "row-gap":
            style.row_gap = parse_length(val, default=LENGTH_ZERO)
        elif prop == "column-gap":
            style.column_gap = parse_length(val, default=LENGTH_ZERO)
        elif prop == "margin-top":
            style.margin_top = parse_length(val, default=LENGTH_ZERO)
        elif prop == "margin-right":
            style.margin_right = parse_length(val, default=LENGTH_ZERO)
        elif prop == "margin-bottom":
            style.margin_bottom = parse_length(val, default=LENGTH_ZERO)
        elif prop == "margin-left":
            style.margin_left = parse_length(val, default=LENGTH_ZERO)
        elif prop == "padding-top":
            style.padding_top = parse_length(val, default=LENGTH_ZERO)
        elif prop == "padding-right":
            style.padding_right = parse_length(val, default=LENGTH_ZERO)
        elif prop == "padding-bottom":
            style.padding_bottom = parse_length(val, default=LENGTH_ZERO)
        elif prop == "padding-left":
            style.padding_left = parse_length(val, default=LENGTH_ZERO)
        elif prop == "border-width":
            ln = parse_length(val, default=LENGTH_ZERO)
            style.border_width = max(0.0, ln.value if ln.unit == "px" else 0.0)
        elif prop == "border-color":
            col = parse_color(val)
            if col is not None:
                style.border_color = col
        elif prop == "border-radius":
            parts = _split_css_values(val)
            if parts:
                ln = parse_length(parts[0], default=LENGTH_ZERO)
                style.border_radius = max(0.0, ln.value)
        elif prop == "background-color":
            col = parse_color(val)
            if col is not None:
                style.background_color = col
        elif prop == "background-image":
            style.background_image = parse_image_ref(val)
        elif prop == "background-slice":
            style.background_slice = parse_slice_insets(val)
        elif prop == "color":
            col = parse_color(val)
            if col is not None:
                style.color = col
        elif prop == "font-family":
            fam = _unquote(val)
            style.font_family = None if not fam or fam.lower() in ("default", "none") else fam
        elif prop == "font-size":
            ln = parse_length(val, default=Length(16.0, "px"))
            if ln.is_definite:
                style.font_size = ln
        elif prop == "text-align":
            if low in ("left", "center", "right"):
                style.text_align = low
        elif prop == "line-height":
            ln = parse_length(val)
            if val.strip().lower().endswith("px") and ln.is_definite:
                style.line_height_px = max(1.0, ln.value)
            else:
                try:
                    style.line_height = max(0.5, float(val))
                    style.line_height_px = None
                except ValueError:
                    pass
        elif prop == "white-space":
            if low in ("normal", "nowrap", "pre"):
                style.white_space = low
        elif prop == "-divyr-antialias":
            style.antialias = low not in ("false", "0", "no", "off")
        elif prop == "opacity":
            try:
                style.opacity = max(0.0, min(1.0, float(val)))
            except ValueError:
                pass
        elif prop == "visibility":
            if low in ("visible", "hidden"):
                style.visibility = low
        elif prop == "overflow":
            if low in ("visible", "hidden", "scroll", "auto"):
                style.overflow = low
                style.overflow_x = low
                style.overflow_y = low
        elif prop == "overflow-x":
            if low in ("visible", "hidden", "scroll", "auto"):
                style.overflow_x = low
        elif prop == "overflow-y":
            if low in ("visible", "hidden", "scroll", "auto"):
                style.overflow_y = low
        elif prop == "pointer-events":
            if low in ("auto", "none"):
                style.pointer_events = low
                style.pointer_events_explicit = True
        elif prop == "z-index":
            try:
                style.z_index = round(float(val))
            except ValueError:
                pass
        elif prop == "transition":
            style.transitions = parse_transitions(val)


def _collect_matched_declarations(
    el: UIElement,
    stylesheets: list[StyleSheet],
    *,
    pseudo_element: str | None = None,
) -> dict[str, str]:
    matched: list[tuple[tuple[int, int, int], int, int, dict[str, str]]] = []
    for sheet_idx, sheet in enumerate(stylesheets):
        for rule in sheet.candidate_rules(el):
            if match_selector(el, rule.selector, pseudo_element=pseudo_element):
                matched.append((rule.selector.specificity, sheet_idx, rule.order, rule.declarations))

    matched.sort(key=lambda item: (item[0], item[1], item[2]))
    merged: dict[str, str] = {}
    for _, _, _, decls in matched:
        merged.update(decls)
    return merged


def resolve_element_style(
    el: UIElement,
    stylesheets: list[StyleSheet],
    parent_style: ComputedStyle | None = None,
) -> tuple[ComputedStyle, ComputedStyle | None, ComputedStyle | None]:
    """Resolve `el`'s `ComputedStyle`, optional `::fill` style, and optional `::thumb` style."""
    style = _make_base_style(el.tag, parent_style)
    raw_decls = _collect_matched_declarations(el, stylesheets, pseudo_element=None)
    if el.inline_style:
        raw_decls.update(el.inline_style)

    custom_vars = dict(style.custom_vars)
    _apply_declarations(style, raw_decls, custom_vars)

    ctag = canonical_tag(el.tag)
    fill_style: ComputedStyle | None = None
    thumb_style: ComputedStyle | None = None

    if ctag in ("progress", "slider"):
        fill_decls = _collect_matched_declarations(el, stylesheets, pseudo_element="fill")
        fill_style = ComputedStyle(background_color=(99, 102, 241, 255))
        if fill_decls:
            _apply_declarations(fill_style, fill_decls, dict(custom_vars))

    if ctag == "slider":
        thumb_decls = _collect_matched_declarations(el, stylesheets, pseudo_element="thumb")
        thumb_style = ComputedStyle(
            width=Length(12.0, "px"),
            height=Length(12.0, "px"),
            background_color=(248, 250, 252, 255),
            border_width=1.0,
            border_color=(99, 102, 241, 255),
            border_radius=6.0,
        )
        if thumb_decls:
            _apply_declarations(thumb_style, thumb_decls, dict(custom_vars))

    return style, fill_style, thumb_style


def _start_or_update_transitions(
    node: UIElement,
    prev_visual: ComputedStyle,
    prev_target: ComputedStyle,
    new_target: ComputedStyle,
) -> None:
    """Compare `prev_target` -> `new_target` and spawn/update `ActiveTransition`s."""
    specs = new_target.transitions
    if not specs:
        node._active_transitions.clear()
        return

    for prop, (attr_name, kind) in ANIMATABLE_PROPERTIES.items():
        spec = _transition_spec_for_prop(specs, prop)
        if spec is None:
            node._active_transitions.pop(prop, None)
            continue

        old_t = getattr(prev_target, attr_name)
        new_t = getattr(new_target, attr_name)
        if old_t != new_t:
            cur_v = getattr(prev_visual, attr_name)
            # Only transition lengths if both start and end are definite with matching units
            if kind == "length" and not (
                isinstance(cur_v, Length)
                and isinstance(new_t, Length)
                and cur_v.is_definite
                and new_t.is_definite
                and cur_v.unit == new_t.unit
            ):
                node._active_transitions.pop(prop, None)
                continue
            if cur_v != new_t:
                node._active_transitions[prop] = ActiveTransition(
                    prop=prop,
                    attr_name=attr_name,
                    kind=kind,
                    start_val=cur_v,
                    end_val=new_t,
                    duration=spec.duration,
                    easing=spec.easing,
                    elapsed=0.0,
                )
            else:
                node._active_transitions.pop(prop, None)

    # Apply currently active transition values onto `new_target` (visual state)
    for tr in node._active_transitions.values():
        raw_t = min(1.0, tr.elapsed / tr.duration) if tr.duration > 0 else 1.0
        k = evaluate_easing(tr.easing, raw_t)
        setattr(new_target, tr.attr_name, interpolate_value(tr.kind, tr.start_val, tr.end_val, k))


def _clone_style_for_target(style: ComputedStyle) -> ComputedStyle:
    """Shallow copy of `ComputedStyle` so `_target_style` stays decoupled from animated visual state."""
    return ComputedStyle(
        display=style.display,
        position=style.position,
        box_sizing=style.box_sizing,
        top=style.top,
        right=style.right,
        bottom=style.bottom,
        left=style.left,
        width=style.width,
        height=style.height,
        min_width=style.min_width,
        max_width=style.max_width,
        min_height=style.min_height,
        max_height=style.max_height,
        flex_direction=style.flex_direction,
        justify_content=style.justify_content,
        align_items=style.align_items,
        align_self=style.align_self,
        flex_grow=style.flex_grow,
        flex_shrink=style.flex_shrink,
        flex_basis=style.flex_basis,
        flex_wrap=style.flex_wrap,
        row_gap=style.row_gap,
        column_gap=style.column_gap,
        margin_top=style.margin_top,
        margin_right=style.margin_right,
        margin_bottom=style.margin_bottom,
        margin_left=style.margin_left,
        padding_top=style.padding_top,
        padding_right=style.padding_right,
        padding_bottom=style.padding_bottom,
        padding_left=style.padding_left,
        border_width=style.border_width,
        border_color=style.border_color,
        border_radius=style.border_radius,
        background_color=style.background_color,
        background_image=style.background_image,
        background_slice=style.background_slice,
        color=style.color,
        font_family=style.font_family,
        font_size=style.font_size,
        text_align=style.text_align,
        line_height=style.line_height,
        line_height_px=style.line_height_px,
        white_space=style.white_space,
        antialias=style.antialias,
        opacity=style.opacity,
        visibility=style.visibility,
        overflow=style.overflow,
        overflow_x=style.overflow_x,
        overflow_y=style.overflow_y,
        pointer_events=style.pointer_events,
        pointer_events_explicit=style.pointer_events_explicit,
        z_index=style.z_index,
        transitions=style.transitions,
        custom_vars=dict(style.custom_vars),
    )


def resolve_tree_styles(root: UIElement, stylesheets: list[StyleSheet]) -> bool:
    """Resolve styles recursively for the tree rooted at `root`.

    Returns True if any node's layout-affecting style properties changed.
    """
    layout_changed = False

    def _walk(node: UIElement, parent_style: ComputedStyle | None) -> None:
        nonlocal layout_changed
        prev_visual = node.computed_style
        prev_target = node._target_style or prev_visual
        prev_sig = prev_visual.layout_signature() if node._style_resolved else None

        new_style, new_fill, new_thumb = resolve_element_style(node, stylesheets, parent_style)
        target_snapshot = _clone_style_for_target(new_style)

        if node._style_resolved:
            _start_or_update_transitions(node, prev_visual, prev_target, new_style)
        else:
            node._active_transitions.clear()

        node._target_style = target_snapshot
        node.computed_style = new_style
        node.fill_style = new_fill
        node.thumb_style = new_thumb
        node._style_resolved = True

        if prev_sig is None or new_style.layout_signature() != prev_sig:
            layout_changed = True
        for child in node.children:
            _walk(child, target_snapshot)

    _walk(root, None)
    return layout_changed


def step_node_transitions(root: UIElement, dt: float) -> tuple[bool, bool]:
    """Advance active CSS transitions by `dt` seconds.

    Returns `(any_paint_dirty, any_layout_dirty)`. Zero work when idle.
    """
    if dt <= 0.0:
        return (False, False)
    paint_dirty = False
    layout_dirty = False

    for node in root.walk():
        if not node._active_transitions:
            continue
        finished: list[str] = []
        for prop, tr in node._active_transitions.items():
            tr.elapsed += dt
            raw_t = min(1.0, tr.elapsed / tr.duration) if tr.duration > 0 else 1.0
            k = evaluate_easing(tr.easing, raw_t)
            val = interpolate_value(tr.kind, tr.start_val, tr.end_val, k)
            setattr(node.computed_style, tr.attr_name, val)
            paint_dirty = True
            if prop in LAYOUT_PROPERTIES:
                layout_dirty = True
            if raw_t >= 1.0:
                finished.append(prop)
        for prop in finished:
            node._active_transitions.pop(prop, None)

    return (paint_dirty, layout_dirty)
