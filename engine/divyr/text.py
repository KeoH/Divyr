"""Dynamic text overlay subsystem (`write`, `delete_text`, `delete_all_texts`).

Uses bundled `DejaVuSans.ttf` via Pillow `ImageFont` for crisp antialiased rendering
in CPU/headless mode (and for text measurement), with direct Raylib GPU text support.
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import Callable

from PIL import Image, ImageDraw, ImageFont

from .backends.base import Rect, Surface, bundled_font_path
from .paths import resolve_resource_path


def load_pil_font(font_path: str | None, size: int) -> ImageFont.FreeTypeFont | ImageFont.ImageFont:
    """Load a FreeType font at `size` px, falling back cleanly to bundled `DejaVuSans.ttf`."""
    sz = max(6, int(size))
    if font_path:
        resolved = resolve_resource_path(font_path)
        if resolved.is_file():
            try:
                return ImageFont.truetype(str(resolved), sz)
            except OSError:
                pass
    bundled = bundled_font_path("DejaVuSans.ttf")
    if bundled.is_file():
        try:
            return ImageFont.truetype(str(bundled), sz)
        except OSError:
            pass
    return ImageFont.load_default()


def render_pil_text(
    font: ImageFont.FreeTypeFont | ImageFont.ImageFont,
    text: str,
    color: tuple[int, int, int] | tuple[int, int, int, int],
    *,
    antialias: bool = True,
) -> Surface:
    """Render a single line of text to an RGBA `Surface` with smooth antialiased alpha."""
    if not text:
        return Surface((1, 1), (0, 0, 0, 0))
    rgba = (
        (int(color[0]), int(color[1]), int(color[2]), int(color[3]))
        if len(color) >= 4
        else (int(color[0]), int(color[1]), int(color[2]), 255)
    )
    dummy = Image.new("RGBA", (1, 1), (0, 0, 0, 0))
    draw = ImageDraw.Draw(dummy)
    bbox = draw.textbbox((0, 0), text, font=font)
    w = max(1, int(bbox[2] - bbox[0]) + 2)
    h = max(1, int(bbox[3] - bbox[1]) + 2)

    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    if not antialias:
        d.fontmode = "1"
    d.text((-bbox[0] + 1, -bbox[1] + 1), text, font=font, fill=rgba)
    return Surface(img)


@dataclass
class TextEntry:
    """A managed on-screen text label (classic DIV `write()`)."""

    id: int
    x: float
    y: float
    text: str | Callable[[], str]
    color: tuple[int, int, int] = (255, 255, 255)
    align: str = "left"  # "left", "center", "right"
    valign: str = "top"  # "top", "middle", "bottom"
    font_size: int = 16
    font_path: str | None = None
    region: int = 0
    z: int = -1000
    antialias: bool = True


class TextManager:
    """Renders and manages dynamic text entries with bundled TTF font caching."""

    def __init__(self) -> None:
        self._next_id: int = 1
        self._entries: dict[int, TextEntry] = {}
        self._font_cache: dict[tuple[str | None, int], ImageFont.FreeTypeFont | ImageFont.ImageFont] = {}

    def _get_font(
        self,
        font_path: str | None,
        size: int,
    ) -> ImageFont.FreeTypeFont | ImageFont.ImageFont:
        key = (font_path, max(6, int(size)))
        font = self._font_cache.get(key)
        if font is not None:
            return font
        font = load_pil_font(font_path, key[1])
        self._font_cache[key] = font
        return font

    def render_entry_surface(self, text: str, entry: TextEntry) -> Surface:
        font = self._get_font(entry.font_path, entry.font_size)
        return render_pil_text(font, text, entry.color, antialias=entry.antialias)

    def write(
        self,
        x: float,
        y: float,
        text: str | Callable[[], str],
        *,
        color: tuple[int, int, int] = (255, 255, 255),
        align: str = "left",
        valign: str = "top",
        size: int = 16,
        font: str | Path | None = None,
        region: int = 0,
        z: int = -1000,
        antialias: bool = True,
    ) -> int:
        """Create a managed dynamic text entry and return its integer ID.

        Defaults to `size=16` and `antialias=True` using bundled `DejaVuSans.ttf`.
        """
        tid = self._next_id
        self._next_id += 1
        self._entries[tid] = TextEntry(
            id=tid,
            x=float(x),
            y=float(y),
            text=text,
            color=color,
            align=align,
            valign=valign,
            font_size=int(size),
            font_path=str(font) if font is not None else None,
            region=int(region),
            z=int(z),
            antialias=antialias,
        )
        return tid

    def update_text(self, text_id: int, text: str | Callable[[], str]) -> bool:
        entry = self._entries.get(text_id)
        if entry is None:
            return False
        entry.text = text
        return True

    def delete_text(self, text_id: int) -> bool:
        return self._entries.pop(text_id, None) is not None

    def delete_all_texts(self) -> None:
        self._entries.clear()

    def get(self, text_id: int) -> TextEntry | None:
        return self._entries.get(text_id)

    def iter_ordered(self) -> list[TextEntry]:
        return sorted(self._entries.values(), key=lambda e: (-e.z, e.id))

    def render(self, surface: Surface, regions: dict[int, Rect]) -> None:
        if not self._entries:
            return
        for entry in self.iter_ordered():
            content = entry.text() if callable(entry.text) else str(entry.text)
            if not content:
                continue
            rendered = self.render_entry_surface(content, entry)
            tw, th = rendered.get_size()

            draw_x = entry.x
            if entry.align == "center":
                draw_x -= tw / 2.0
            elif entry.align == "right":
                draw_x -= tw

            draw_y = entry.y
            if entry.valign == "middle":
                draw_y -= th / 2.0
            elif entry.valign == "bottom":
                draw_y -= th

            clip = regions.get(entry.region, regions[0])
            surface.set_clip(clip)
            surface.blit(rendered, (round(draw_x), round(draw_y)))

    def __len__(self) -> int:
        return len(self._entries)
