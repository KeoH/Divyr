"""Backend protocols and CPU-side primitives (`Rect`, `Surface`, `AlphaMask`, `SoundHandle`)."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING, Any, Protocol

from PIL import Image, ImageDraw

if TYPE_CHECKING:
    from ..process import Process
    from ..renderer import InputState
    from ..scene3d import Scene3D
    from ..scroll import ScrollManager
    from ..text import TextManager
    from ..ui.manager import UIManager

ASSETS_DIR = Path(__file__).resolve().parent.parent / "assets"
FONTS_DIR = ASSETS_DIR / "fonts"
SHADERS_DIR = ASSETS_DIR / "shaders"


def bundled_font_path(filename: str = "DejaVuSans.ttf") -> Path:
    """Return path to a font bundled inside `divyr/assets/fonts/`."""
    return FONTS_DIR / filename


def bundled_shader_path(filename: str) -> Path:
    """Return path to a built-in GLSL shader inside `divyr/assets/shaders/`."""
    return SHADERS_DIR / filename


@dataclass(slots=True)
class Rect:
    """Backend-agnostic integer rectangle compatible with DIV regions & UI rects."""

    x: int
    y: int
    width: int
    height: int

    def __init__(self, x: float, y: float, width: float, height: float) -> None:
        self.x = int(x)
        self.y = int(y)
        self.width = int(width)
        self.height = int(height)

    @property
    def left(self) -> int:
        return self.x

    @property
    def top(self) -> int:
        return self.y

    @property
    def right(self) -> int:
        return self.x + self.width

    @property
    def bottom(self) -> int:
        return self.y + self.height

    @property
    def w(self) -> int:
        return self.width

    @property
    def h(self) -> int:
        return self.height

    @property
    def size(self) -> tuple[int, int]:
        return (self.width, self.height)

    @property
    def topleft(self) -> tuple[int, int]:
        return (self.x, self.y)

    @property
    def centerx(self) -> int:
        return self.x + self.width // 2

    @property
    def centery(self) -> int:
        return self.y + self.height // 2

    def colliderect(self, other: Rect) -> bool:
        return (
            self.width > 0
            and self.height > 0
            and other.width > 0
            and other.height > 0
            and self.left < other.right
            and self.right > other.left
            and self.top < other.bottom
            and self.bottom > other.top
        )

    def clip(self, other: Rect) -> Rect:
        x1 = max(self.left, other.left)
        y1 = max(self.top, other.top)
        x2 = min(self.right, other.right)
        y2 = min(self.bottom, other.bottom)
        if x2 <= x1 or y2 <= y1:
            return Rect(x1, y1, 0, 0)
        return Rect(x1, y1, x2 - x1, y2 - y1)

    def copy(self) -> Rect:
        return Rect(self.x, self.y, self.width, self.height)


class AlphaMask:
    """Pure-Python bit-packed row bitmask for pixel-perfect 2D collision."""

    __slots__ = ("width", "height", "rows")

    def __init__(self, width: int, height: int, rows: list[int]) -> None:
        self.width = int(width)
        self.height = int(height)
        self.rows = rows

    @classmethod
    def from_image(cls, image: Image.Image, threshold: int = 127) -> AlphaMask:
        rgba = image if image.mode == "RGBA" else image.convert("RGBA")
        w, h = rgba.size
        alpha_bytes = rgba.getchannel("A").tobytes()
        rows: list[int] = []
        for y in range(h):
            row_bits = 0
            row_off = y * w
            for x in range(w):
                if alpha_bytes[row_off + x] > threshold:
                    row_bits |= 1 << x
            rows.append(row_bits)
        return cls(w, h, rows)

    @classmethod
    def from_surface(cls, surface: Surface, threshold: int = 127) -> AlphaMask:
        return cls.from_image(surface.image, threshold=threshold)

    def overlap(self, other: AlphaMask, offset: tuple[int, int]) -> tuple[int, int] | None:
        """Return first overlapping local `(x, y)` in `self`, or None if disjoint.

        `offset = (other_left - self_left, other_top - self_top)`.
        """
        ox, oy = int(offset[0]), int(offset[1])

        y_start = max(0, oy)
        y_end = min(self.height, oy + other.height)
        if y_start >= y_end:
            return None

        if ox >= self.width or ox + other.width <= 0:
            return None

        self_rows = self.rows
        other_rows = other.rows

        if ox >= 0:
            for y in range(y_start, y_end):
                a_row = self_rows[y]
                if not a_row:
                    continue
                b_row = other_rows[y - oy]
                if not b_row:
                    continue
                hit = a_row & (b_row << ox)
                if hit:
                    lsb = hit & -hit
                    return (lsb.bit_length() - 1, y)
        else:
            shift = -ox
            for y in range(y_start, y_end):
                a_row = self_rows[y]
                if not a_row:
                    continue
                b_row = other_rows[y - oy]
                if not b_row:
                    continue
                hit = a_row & (b_row >> shift)
                if hit:
                    lsb = hit & -hit
                    return (lsb.bit_length() - 1, y)

        return None


def _normalize_rgba(color: tuple[int, ...]) -> tuple[int, int, int, int]:
    if len(color) == 3:
        return (int(color[0]), int(color[1]), int(color[2]), 255)
    return (int(color[0]), int(color[1]), int(color[2]), int(color[3]))


class Surface:
    """CPU-backed RGBA image surface powered by Pillow (zero OpenGL dependency)."""

    def __init__(
        self,
        size_or_image: tuple[int, int] | Image.Image,
        color: tuple[int, ...] = (0, 0, 0, 0),
    ) -> None:
        if isinstance(size_or_image, Image.Image):
            self.image: Image.Image = (
                size_or_image if size_or_image.mode == "RGBA" else size_or_image.convert("RGBA")
            )
        else:
            w = max(1, int(size_or_image[0]))
            h = max(1, int(size_or_image[1]))
            self.image = Image.new("RGBA", (w, h), _normalize_rgba(color))
        self._clip: Rect | None = None
        self._version: int = 0

    @classmethod
    def from_file(cls, path: str | Path) -> Surface:
        with Image.open(path) as img:
            return cls(img.convert("RGBA"))

    @property
    def width(self) -> int:
        return self.image.width

    @property
    def height(self) -> int:
        return self.image.height

    def get_width(self) -> int:
        return self.image.width

    def get_height(self) -> int:
        return self.image.height

    def get_size(self) -> tuple[int, int]:
        return self.image.size

    def get_at(self, pos: tuple[int, int]) -> tuple[int, int, int, int]:
        px = self.image.getpixel((int(pos[0]), int(pos[1])))
        return (int(px[0]), int(px[1]), int(px[2]), int(px[3]))

    def set_at(self, pos: tuple[int, int], color: tuple[int, ...]) -> None:
        self.image.putpixel((int(pos[0]), int(pos[1])), _normalize_rgba(color))
        self._version += 1

    def get_clip(self) -> Rect:
        if self._clip is None:
            return Rect(0, 0, self.width, self.height)
        return self._clip.copy()

    def set_clip(self, rect: Rect | tuple[int, int, int, int] | None) -> None:
        if rect is None:
            self._clip = None
            return
        full = Rect(0, 0, self.width, self.height)
        r = rect if isinstance(rect, Rect) else Rect(rect[0], rect[1], rect[2], rect[3])
        self._clip = full.clip(r)

    def copy(self) -> Surface:
        return Surface(self.image.copy())

    def subsurface(self, rect: Rect | tuple[int, int, int, int]) -> Surface:
        r = rect if isinstance(rect, Rect) else Rect(rect[0], rect[1], rect[2], rect[3])
        x1 = max(0, min(self.width, r.left))
        y1 = max(0, min(self.height, r.top))
        x2 = max(x1, min(self.width, r.right))
        y2 = max(y1, min(self.height, r.bottom))
        if x2 <= x1 or y2 <= y1:
            return Surface((1, 1), (0, 0, 0, 0))
        return Surface(self.image.crop((x1, y1, x2, y2)))

    def save(self, path: str | Path) -> None:
        self.image.save(str(path))

    def fill(
        self,
        color: tuple[int, ...],
        rect: Rect | tuple[int, int, int, int] | None = None,
    ) -> None:
        rgba = _normalize_rgba(color)
        target = self.get_clip()
        if rect is not None:
            r = rect if isinstance(rect, Rect) else Rect(rect[0], rect[1], rect[2], rect[3])
            target = target.clip(r)
        if target.width <= 0 or target.height <= 0:
            return
        if target.left == 0 and target.top == 0 and target.width == self.width and target.height == self.height:
            self.image.paste(rgba, (0, 0, self.width, self.height))
        else:
            self.image.paste(rgba, (target.left, target.top, target.right, target.bottom))
        self._version += 1

    def multiply_alpha(self, alpha_byte: int) -> None:
        """Scale all pixel alphas by `alpha_byte / 255` in place."""
        a = max(0, min(255, int(alpha_byte)))
        if a >= 255:
            return
        r, g, b, alpha = self.image.split()
        factor = a / 255.0
        alpha = alpha.point(lambda p: int(p * factor))
        self.image = Image.merge("RGBA", (r, g, b, alpha))
        self._version += 1

    def draw_rect(
        self,
        color: tuple[int, ...],
        rect: Rect,
        *,
        width: int = 0,
        border_radius: int = 0,
    ) -> None:
        rgba = _normalize_rgba(color)
        if rect.width <= 0 or rect.height <= 0 or rgba[3] <= 0:
            return
        clip = self.get_clip()
        inter = clip.clip(rect)
        if inter.width <= 0 or inter.height <= 0:
            return

        rad = max(0, min(int(border_radius), rect.width // 2, rect.height // 2))
        overlay = Image.new("RGBA", (rect.width, rect.height), (0, 0, 0, 0))
        draw = ImageDraw.Draw(overlay)
        box = (0, 0, rect.width - 1, rect.height - 1)
        if width <= 0:
            if rad > 0:
                draw.rounded_rectangle(box, radius=rad, fill=rgba)
            else:
                draw.rectangle(box, fill=rgba)
        else:
            if rad > 0:
                draw.rounded_rectangle(box, radius=rad, outline=rgba, width=int(width))
            else:
                draw.rectangle(box, outline=rgba, width=int(width))

        self.blit(Surface(overlay), (rect.left, rect.top))

    def blit(
        self,
        src: Surface,
        dest: tuple[float, float],
        area: Rect | tuple[int, int, int, int] | None = None,
    ) -> None:
        dx, dy = int(round(dest[0])), int(round(dest[1]))
        src_img = src.image
        if area is not None:
            ar = area if isinstance(area, Rect) else Rect(area[0], area[1], area[2], area[3])
            src_img = src_img.crop((ar.left, ar.top, ar.right, ar.bottom))

        sw, sh = src_img.size
        if sw <= 0 or sh <= 0:
            return

        clip = self.get_clip()
        dst_rect = Rect(dx, dy, sw, sh)
        vis = clip.clip(dst_rect)
        if vis.width <= 0 or vis.height <= 0:
            return

        crop_x = vis.left - dx
        crop_y = vis.top - dy
        if crop_x != 0 or crop_y != 0 or vis.width != sw or vis.height != sh:
            src_img = src_img.crop((crop_x, crop_y, crop_x + vis.width, crop_y + vis.height))

        region = self.image.crop((vis.left, vis.top, vis.right, vis.bottom))
        composited = Image.alpha_composite(region, src_img)
        self.image.paste(composited, (vis.left, vis.top))
        self._version += 1

    def scaled(self, size: tuple[int, int], *, smooth: bool = False) -> Surface:
        tw = max(1, int(size[0]))
        th = max(1, int(size[1]))
        resample = Image.Resampling.BILINEAR if smooth else Image.Resampling.NEAREST
        return Surface(self.image.resize((tw, th), resample=resample))

    def flipped(self, flip_h: bool, flip_v: bool) -> Surface:
        img = self.image
        if flip_h:
            img = img.transpose(Image.Transpose.FLIP_LEFT_RIGHT)
        if flip_v:
            img = img.transpose(Image.Transpose.FLIP_TOP_BOTTOM)
        return Surface(img.copy() if img is self.image else img)

    def rotated(self, angle_deg: float, *, smooth: bool = True) -> Surface:
        resample = Image.Resampling.BICUBIC if smooth else Image.Resampling.NEAREST
        # Pillow rotate(angle) rotates counter-clockwise visually on screen (+x right, +y down),
        # matching classic DIV counter-clockwise rotation convention.
        return Surface(self.image.rotate(float(angle_deg), resample=resample, expand=True))


@dataclass
class SoundHandle:
    """Backend-agnostic loaded sound handle."""

    path: Path
    name: str
    backend_data: Any = None


class UIPainter(Protocol):
    """Abstract UI rendering surface backend."""

    def render_document_to_surface(self, doc: Any, viewport: tuple[int, int]) -> Surface:
        ...


class EngineBackend(Protocol):
    """Unified rendering, windowing, input, and audio backend protocol."""

    name: str
    canvas: Surface | None
    window: Surface | None
    last_draw_calls: int
    last_triangles: int

    def init(self) -> None:
        ...

    def shutdown(self) -> None:
        ...

    def window_size(self) -> tuple[int, int]:
        ...

    def poll_input(self, input_state: InputState, logical_size: tuple[int, int]) -> None:
        ...

    def set_cursor_locked(self, locked: bool) -> None:
        ...

    def set_text_input_enabled(self, enabled: bool) -> None:
        ...

    def render_frame(
        self,
        processes: list[Process],
        scroll_manager: ScrollManager | None = None,
        text_manager: TextManager | None = None,
        ui_manager: UIManager | None = None,
        scene_3d: Scene3D | None = None,
        collision_3d: Any = None,
        regions: dict[int, Rect] | None = None,
        clear_color: tuple[int, int, int] = (15, 17, 26),
        transform_cache: Any = None,
        vfx: Any = None,
        lighting_2d: Any = None,
    ) -> None:
        ...

    def load_sound(self, path: Path) -> SoundHandle | None:
        ...

    def play_sound(
        self,
        handle: SoundHandle,
        volume: float = 1.0,
        pan: float = 0.0,
        pitch: float = 1.0,
        loops: int = 0,
    ) -> bool:
        ...

    def play_music(self, path: Path, loops: int = -1, volume: float = 1.0) -> bool:
        ...

    def stop_music(self) -> None:
        ...

    def set_music_volume(self, volume: float) -> None:
        ...

    def play_music_stems(
        self,
        stems: dict[str, Path],
        loops: int = -1,
        volumes: dict[str, float] | None = None,
    ) -> bool:
        ...

    def set_music_stem_volume(self, name: str, volume: float) -> None:
        ...

    def stop_music_stems(self) -> None:
        ...

    def update_audio(self) -> None:
        ...
