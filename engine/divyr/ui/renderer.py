"""Backend-agnostic UI renderer with 3-level dirty flags, LRU caches, 9-slice, widgets, and IPC debug overlay.

Renders `UIDocument` trees onto cached RGBA `Surface`s (Pillow) which are blitted directly
in `HeadlessBackend` and lazily uploaded to GPU `Texture2D`/`RenderTexture2D` in `RaylibBackend`.
"""

from __future__ import annotations

from collections import OrderedDict
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw, ImageFont

from .. import fpg as fpg_mod
from ..backends.base import Rect, Surface
from ..paths import resolve_resource_path
from ..text import load_pil_font, render_pil_text
from .css import ComputedStyle, ImageRef, parse_image_ref, resolve_tree_styles
from .dom import DirtyFlags, UIDocument, UIElement
from .layout import FlexboxLayoutEngine, LayoutEngine


def render_nine_slice(
    src: Surface,
    target_w: int,
    target_h: int,
    top: int,
    right: int,
    bottom: int,
    left: int,
) -> Surface:
    """Scale `src` using 9-slice insets `(top, right, bottom, left)` preserving sharp corners."""
    tw = max(1, int(target_w))
    th = max(1, int(target_h))
    sw, sh = src.get_size()
    if sw <= 0 or sh <= 0:
        return Surface((tw, th), (0, 0, 0, 0))

    sl = max(0, min(int(left), sw))
    sr = max(0, min(int(right), sw - sl))
    st = max(0, min(int(top), sh))
    sb = max(0, min(int(bottom), sh - st))

    dl, dr = sl, sr
    if dl + dr > tw and (dl + dr) > 0:
        scale_x = tw / float(dl + dr)
        dl = int(dl * scale_x)
        dr = tw - dl

    dt, db = st, sb
    if dt + db > th and (dt + db) > 0:
        scale_y = th / float(dt + db)
        dt = int(dt * scale_y)
        db = th - dt

    scw = max(0, sw - sl - sr)
    sch = max(0, sh - st - sb)
    dcw = max(0, tw - dl - dr)
    dch = max(0, th - dt - db)

    out = Surface((tw, th), (0, 0, 0, 0))

    src_xs = (0, sl, sw - sr)
    src_ws = (sl, scw, sr)
    dst_xs = (0, dl, tw - dr)
    dst_ws = (dl, dcw, dr)

    src_ys = (0, st, sh - sb)
    src_hs = (st, sch, sb)
    dst_ys = (0, dt, th - db)
    dst_hs = (dt, dch, db)

    for row in range(3):
        sh_i = src_hs[row]
        dh_i = dst_hs[row]
        if sh_i <= 0 or dh_i <= 0:
            continue
        for col in range(3):
            sw_i = src_ws[col]
            dw_i = dst_ws[col]
            if sw_i <= 0 or dw_i <= 0:
                continue
            sub = src.subsurface(Rect(src_xs[col], src_ys[row], sw_i, sh_i))
            if (sw_i, sh_i) == (dw_i, dh_i):
                out.blit(sub, (dst_xs[col], dst_ys[row]))
            else:
                scaled = sub.scaled((dw_i, dh_i), smooth=False)
                out.blit(scaled, (dst_xs[col], dst_ys[row]))

    return out


class UIRenderer:
    """Renders `UIDocument` trees onto cached RGBA `Surface`s with LRU asset caches."""

    def __init__(
        self,
        layout_engine: LayoutEngine | None = None,
        *,
        text_cache_size: int = 512,
        image_cache_size: int = 256,
        nine_slice_cache_size: int = 256,
    ) -> None:
        self.layout_engine: LayoutEngine = layout_engine or FlexboxLayoutEngine()
        self._text_cache_max = max(16, text_cache_size)
        self._image_cache_max = max(16, image_cache_size)
        self._nine_slice_cache_max = max(16, nine_slice_cache_size)

        self._font_cache: dict[tuple[str | None, int], ImageFont.FreeTypeFont | ImageFont.ImageFont] = {}
        self._text_cache: OrderedDict[tuple[Any, ...], Surface] = OrderedDict()
        self._image_cache: OrderedDict[str, Surface | None] = OrderedDict()
        self._nine_slice_cache: OrderedDict[tuple[Any, ...], Surface] = OrderedDict()

        self.style_passes: int = 0
        self.layout_passes: int = 0
        self.paint_passes: int = 0

    def clear_caches(self) -> None:
        self._text_cache.clear()
        self._image_cache.clear()
        self._nine_slice_cache.clear()

    # ---- Font & Text Measurement / Rendering ----

    def _resolve_font_size(self, style: ComputedStyle, viewport: tuple[float, float]) -> int:
        vw, vh = viewport
        px = style.font_size.resolve(16.0, vw, vh, 16.0)
        return max(6, round(px if px is not None else 16.0))

    def _get_font(
        self,
        font_family: str | None,
        size_px: int,
        extra_bases: tuple[Path, ...] = (),
    ) -> ImageFont.FreeTypeFont | ImageFont.ImageFont:
        sz = max(6, int(size_px))
        key = (font_family, sz)
        cached = self._font_cache.get(key)
        if cached is not None:
            return cached

        resolved_path: str | None = None
        if font_family:
            cand = resolve_resource_path(font_family, extra_bases=extra_bases)
            if cand.is_file():
                resolved_path = str(cand)
        font = load_pil_font(resolved_path, sz)
        self._font_cache[key] = font
        return font

    @staticmethod
    def _font_text_width(font: ImageFont.FreeTypeFont | ImageFont.ImageFont, text: str) -> int:
        if not text:
            return 0
        dummy = Image.new("RGBA", (1, 1), (0, 0, 0, 0))
        bbox = ImageDraw.Draw(dummy).textbbox((0, 0), text, font=font)
        return max(0, int(bbox[2] - bbox[0]))

    @staticmethod
    def _font_linesize(font: ImageFont.FreeTypeFont | ImageFont.ImageFont, size_px: int) -> int:
        if hasattr(font, "getmetrics"):
            ascent, descent = font.getmetrics()
            return max(size_px, int(ascent + descent))
        return max(8, int(size_px * 1.2))

    def _wrap_lines(
        self,
        font: ImageFont.FreeTypeFont | ImageFont.ImageFont,
        text: str,
        max_width: float | None,
        white_space: str,
    ) -> list[str]:
        if not text:
            return []
        paragraphs = text.split("\n")
        if max_width is None or white_space == "nowrap" or max_width <= 0:
            return paragraphs

        lines: list[str] = []
        for para in paragraphs:
            words = para.split(" ")
            if not words:
                lines.append("")
                continue
            cur = words[0]
            for word in words[1:]:
                cand = f"{cur} {word}"
                if self._font_text_width(font, cand) <= max_width:
                    cur = cand
                else:
                    lines.append(cur)
                    cur = word
            lines.append(cur)
        return lines

    def _measure_text(
        self,
        text: str,
        style: ComputedStyle,
        max_width: float | None,
        viewport: tuple[float, float],
        extra_bases: tuple[Path, ...],
    ) -> tuple[float, float]:
        if not text:
            return (0.0, 0.0)
        size_px = self._resolve_font_size(style, viewport)
        font = self._get_font(style.font_family, size_px, extra_bases)
        lines = self._wrap_lines(font, text, max_width, style.white_space)
        if not lines:
            return (0.0, 0.0)

        base_line_h = self._font_linesize(font, size_px)
        line_h = (
            round(style.line_height_px)
            if style.line_height_px is not None
            else max(base_line_h, round(size_px * style.line_height))
        )
        max_w = max(self._font_text_width(font, line) for line in lines)
        total_h = base_line_h if len(lines) == 1 else (line_h * (len(lines) - 1) + base_line_h)
        return (float(max_w), float(total_h))

    def _render_text_surface(
        self,
        text: str,
        style: ComputedStyle,
        max_width: float | None,
        viewport: tuple[float, float],
        extra_bases: tuple[Path, ...],
        *,
        override_color: tuple[int, int, int, int] | None = None,
    ) -> Surface | None:
        if not text:
            return None
        size_px = self._resolve_font_size(style, viewport)
        wrap_key = None if (max_width is None or style.white_space == "nowrap") else round(max_width)
        col = override_color if override_color is not None else style.color
        color_rgb = col[:3]
        color_a = col[3]
        if color_a <= 0:
            return None

        key = (
            style.font_family,
            size_px,
            text,
            col,
            bool(style.antialias),
            wrap_key,
            style.text_align,
            style.line_height,
            style.line_height_px,
            style.white_space,
        )
        cached = self._text_cache.get(key)
        if cached is not None:
            self._text_cache.move_to_end(key)
            return cached

        font = self._get_font(style.font_family, size_px, extra_bases)
        lines = self._wrap_lines(font, text, max_width, style.white_space)
        if not lines:
            return None

        rendered_lines = [
            render_pil_text(font, line, color_rgb, antialias=style.antialias) for line in lines
        ]
        base_line_h = self._font_linesize(font, size_px)
        line_h = (
            round(style.line_height_px)
            if style.line_height_px is not None
            else max(base_line_h, round(size_px * style.line_height))
        )
        surf_w = max(1, max(s.get_width() for s in rendered_lines))
        surf_h = max(
            1,
            rendered_lines[0].get_height()
            if len(rendered_lines) == 1
            else (line_h * (len(rendered_lines) - 1) + rendered_lines[-1].get_height()),
        )

        out = Surface((surf_w, surf_h), (0, 0, 0, 0))
        y = 0
        for line_surf in rendered_lines:
            lw = line_surf.get_width()
            if style.text_align == "center":
                lx = (surf_w - lw) // 2
            elif style.text_align == "right":
                lx = surf_w - lw
            else:
                lx = 0
            out.blit(line_surf, (lx, y))
            y += line_h

        if color_a < 255:
            out.multiply_alpha(color_a)

        self._text_cache[key] = out
        if len(self._text_cache) > self._text_cache_max:
            self._text_cache.popitem(last=False)
        return out

    # ---- Image & FPG Resolution ----

    def _resolve_image_ref(
        self,
        ref: ImageRef | None,
        doc: UIDocument,
    ) -> tuple[Surface | None, tuple[int, int, int, int] | None]:
        if ref is None:
            return (None, None)

        if ref.kind == "fpg":
            fpg_obj = doc.fpgs.get(ref.source)
            if fpg_obj is None:
                lookup: Any = ref.source
                try:
                    lookup = int(ref.source)
                except ValueError:
                    pass
                fpg_obj = fpg_mod.resolve_fpg(lookup)
                if fpg_obj is None and isinstance(lookup, int):
                    fpg_obj = fpg_mod.resolve_fpg(ref.source)
            if fpg_obj is None or ref.key is None:
                return (None, None)
            entry = fpg_obj.get(ref.key)
            if entry is None and isinstance(ref.key, str):
                try:
                    entry = fpg_obj.get(int(ref.key))
                except ValueError:
                    pass
            if entry is None:
                return (None, None)
            ns_raw = getattr(entry, "nine_slice", None)
            ns_tuple: tuple[int, int, int, int] | None = None
            if ns_raw and len(ns_raw) == 4:
                ns_tuple = (int(ns_raw[0]), int(ns_raw[1]), int(ns_raw[2]), int(ns_raw[3]))
            return (entry.surface, ns_tuple)

        extra_bases: tuple[Path, ...] = (doc.source_path.parent,) if doc.source_path else ()
        resolved = resolve_resource_path(ref.source, extra_bases=extra_bases)
        cache_key = str(resolved)
        if cache_key in self._image_cache:
            self._image_cache.move_to_end(cache_key)
            return (self._image_cache[cache_key], None)

        surf: Surface | None = None
        if resolved.is_file():
            try:
                surf = Surface.from_file(resolved)
            except OSError:
                surf = None

        self._image_cache[cache_key] = surf
        if len(self._image_cache) > self._image_cache_max:
            self._image_cache.popitem(last=False)
        return (surf, None)

    def _get_nine_sliced(
        self,
        src: Surface,
        tw: int,
        th: int,
        insets: tuple[int, int, int, int],
    ) -> Surface:
        key = (id(src), src.get_size(), tw, th, insets)
        cached = self._nine_slice_cache.get(key)
        if cached is not None:
            self._nine_slice_cache.move_to_end(key)
            return cached
        surf = render_nine_slice(src, tw, th, insets[0], insets[1], insets[2], insets[3])
        self._nine_slice_cache[key] = surf
        if len(self._nine_slice_cache) > self._nine_slice_cache_max:
            self._nine_slice_cache.popitem(last=False)
        return surf

    def _measure_image(self, el: UIElement, doc: UIDocument) -> tuple[float, float]:
        ref = parse_image_ref(el.src)
        surf, _ = self._resolve_image_ref(ref, doc)
        if surf is None:
            return (0.0, 0.0)
        w, h = surf.get_size()
        return (float(w), float(h))

    # ---- Layout & Paint Pipeline ----

    def ensure_layout(self, doc: UIDocument, viewport: tuple[int, int]) -> None:
        vw = max(1, int(viewport[0]))
        vh = max(1, int(viewport[1]))

        if doc._last_viewport != (vw, vh):
            doc._last_viewport = (vw, vh)
            doc.dirty |= DirtyFlags.LAYOUT | DirtyFlags.PAINT

        if DirtyFlags.STYLE in doc.dirty:
            layout_changed = resolve_tree_styles(doc.root, doc.stylesheets)
            self.style_passes += 1
            doc.dirty &= ~DirtyFlags.STYLE
            if layout_changed:
                doc.dirty |= DirtyFlags.LAYOUT | DirtyFlags.PAINT
            else:
                doc.dirty |= DirtyFlags.PAINT

        if DirtyFlags.LAYOUT in doc.dirty:
            extra_bases: tuple[Path, ...] = (doc.source_path.parent,) if doc.source_path else ()
            vp_f = (float(vw), float(vh))
            self.layout_engine.compute(
                doc,
                vp_f,
                measure_text=lambda txt, st, mw: self._measure_text(txt, st, mw, vp_f, extra_bases),
                measure_image=lambda el: self._measure_image(el, doc),
            )
            self.layout_passes += 1
            doc.dirty &= ~DirtyFlags.LAYOUT
            doc.dirty |= DirtyFlags.PAINT

    def render_document(self, doc: UIDocument, viewport: tuple[int, int]) -> Surface:
        vw = max(1, int(viewport[0]))
        vh = max(1, int(viewport[1]))
        self.ensure_layout(doc, (vw, vh))

        needs_repaint = (
            DirtyFlags.PAINT in doc.dirty
            or doc._cached_surface is None
            or doc._cached_surface.get_size() != (vw, vh)
        )
        if not needs_repaint and doc._cached_surface is not None:
            return doc._cached_surface

        surf = doc._cached_surface
        if surf is None or surf.get_size() != (vw, vh):
            surf = Surface((vw, vh), (0, 0, 0, 0))
            doc._cached_surface = surf
        else:
            surf.set_clip(None)
            surf.fill((0, 0, 0, 0))

        extra_bases: tuple[Path, ...] = (doc.source_path.parent,) if doc.source_path else ()
        vp_f = (float(vw), float(vh))
        self._paint_element(surf, doc.root, doc, vp_f, extra_bases, (0.0, 0.0))

        doc.dirty = DirtyFlags.NONE
        self.paint_passes += 1
        return surf

    @staticmethod
    def _draw_rect_alpha(
        target: Surface,
        color: tuple[int, int, int, int],
        rect: Rect,
        *,
        width: int = 0,
        border_radius: int = 0,
    ) -> None:
        target.draw_rect(color, rect, width=width, border_radius=border_radius)

    def _paint_element(
        self,
        target: Surface,
        el: UIElement,
        doc: UIDocument,
        viewport: tuple[float, float],
        extra_bases: tuple[Path, ...],
        offset: tuple[float, float],
    ) -> None:
        style = el.computed_style
        if not el.layout_visible or style.display == "none" or style.opacity <= 0.0:
            return

        rx, ry, rw, rh = el.computed_rect
        ox, oy = offset
        irx, iry = round(rx + ox), round(ry + oy)
        irw, irh = max(0, round(rw)), max(0, round(rh))

        if style.opacity < 0.999:
            surf_w, surf_h = target.get_size()
            layer = Surface((surf_w, surf_h), (0, 0, 0, 0))
            prev_clip = target.get_clip()
            layer.set_clip(prev_clip)
            self._paint_element_inner(layer, el, doc, viewport, extra_bases, offset, irx, iry, irw, irh)
            alpha_byte = max(0, min(255, round(style.opacity * 255.0)))
            layer.multiply_alpha(alpha_byte)
            target.blit(layer, (0, 0))
            return

        self._paint_element_inner(target, el, doc, viewport, extra_bases, offset, irx, iry, irw, irh)

    def _paint_slider(
        self,
        target: Surface,
        el: UIElement,
        doc: UIDocument,
        box_rect: Rect,
        content_rect: Rect,
        viewport: tuple[float, float],
    ) -> None:
        style = el.computed_style
        rad = round(style.border_radius)
        track_h = max(4, min(content_rect.height, 6)) if content_rect.height >= 10 else max(2, content_rect.height)
        track_y = content_rect.y + (content_rect.height - track_h) // 2
        track_rect = Rect(content_rect.x, track_y, content_rect.width, track_h)

        if style.background_color[3] > 0:
            self._draw_rect_alpha(target, style.background_color, track_rect, border_radius=max(rad, track_h // 2))

        lo, hi = el.min, el.max
        ratio = max(0.0, min(1.0, (float(el.value) - lo) / (hi - lo) if hi > lo else 0.0))

        fill_w = round(track_rect.width * ratio)
        if fill_w > 0:
            fs = el.fill_style or ComputedStyle(background_color=(99, 102, 241, 255))
            fill_rect = Rect(track_rect.x, track_rect.y, fill_w, track_rect.height)
            fill_rad = round(fs.border_radius) if fs.border_radius > 0 else max(rad, track_h // 2)
            if fs.background_color[3] > 0:
                self._draw_rect_alpha(target, fs.background_color, fill_rect, border_radius=fill_rad)

        ts = el.thumb_style or ComputedStyle(
            background_color=(248, 250, 252, 255),
            border_width=1.0,
            border_color=(99, 102, 241, 255),
            border_radius=6.0,
        )
        vw, vh = viewport
        tw_px = max(6, round(ts.width.resolve(float(box_rect.width), vw, vh, 12.0) or 12.0))
        th_px = max(6, round(ts.height.resolve(float(box_rect.height), vw, vh, 12.0) or 12.0))

        thumb_cx = track_rect.x + round(track_rect.width * ratio)
        thumb_cy = track_rect.centery
        thumb_rect = Rect(thumb_cx - tw_px // 2, thumb_cy - th_px // 2, tw_px, th_px)
        t_rad = round(ts.border_radius) if ts.border_radius > 0 else min(tw_px, th_px) // 2

        thumb_bg = ts.background_color
        if el.active or el.focused:
            thumb_border = (129, 140, 248, 255)
        elif el.hovered:
            thumb_border = (165, 180, 252, 255)
        else:
            thumb_border = ts.border_color

        if thumb_bg[3] > 0:
            self._draw_rect_alpha(target, thumb_bg, thumb_rect, border_radius=t_rad)
        if ts.background_image is not None:
            t_img, _ = self._resolve_image_ref(ts.background_image, doc)
            if t_img is not None:
                scaled = t_img.scaled((tw_px, th_px), smooth=False)
                target.blit(scaled, thumb_rect.topleft)
        tbw = round(ts.border_width)
        if tbw > 0 and thumb_border[3] > 0:
            self._draw_rect_alpha(target, thumb_border, thumb_rect, width=tbw, border_radius=t_rad)

    def _paint_input(
        self,
        target: Surface,
        el: UIElement,
        content_rect: Rect,
        viewport: tuple[float, float],
        extra_bases: tuple[Path, ...],
    ) -> None:
        if content_rect.width <= 0 or content_rect.height <= 0:
            return
        style = el.computed_style
        val = str(el.value)
        is_placeholder = not val and bool(el.placeholder)
        display_text = el.placeholder if is_placeholder else val

        size_px = self._resolve_font_size(style, viewport)
        font = self._get_font(style.font_family, size_px, extra_bases)

        caret_idx = max(0, min(el.caret_pos, len(val)))
        prefix_w = self._font_text_width(font, val[:caret_idx]) if val else 0
        scroll_shift = 0
        if prefix_w > content_rect.width - 3:
            scroll_shift = prefix_w - (content_rect.width - 3)

        prev_clip = target.get_clip()
        target.set_clip(prev_clip.clip(content_rect))

        if display_text:
            col = (148, 163, 184, 190) if is_placeholder else style.color
            txt_surf = self._render_text_surface(
                display_text,
                style,
                None,
                viewport,
                extra_bases,
                override_color=col,
            )
            if txt_surf is not None:
                ty = content_rect.y + (content_rect.height - txt_surf.get_height()) // 2
                target.blit(txt_surf, (content_rect.x - scroll_shift, ty))

        if el.focused and (int(el._caret_timer / 0.5) % 2 == 0):
            caret_x = content_rect.x + prefix_w - scroll_shift
            caret_h = min(content_rect.height, max(8, self._font_linesize(font, size_px)))
            caret_y = content_rect.y + (content_rect.height - caret_h) // 2
            caret_rect = Rect(caret_x, caret_y, 2, caret_h)
            self._draw_rect_alpha(target, style.color, caret_rect)

        target.set_clip(prev_clip)

    def _paint_scrollbars(self, target: Surface, el: UIElement, box_rect: Rect) -> None:
        bw = round(el.computed_style.border_width)
        inner_x = box_rect.x + bw
        inner_y = box_rect.y + bw
        inner_w = max(0, box_rect.width - 2 * bw)
        inner_h = max(0, box_rect.height - 2 * bw)
        if inner_w <= 6 or inner_h <= 6:
            return

        if el.max_scroll_y > 0.5 and el.scroll_content_h > 0.0:
            bar_w = 4
            track_rect = Rect(inner_x + inner_w - bar_w - 2, inner_y + 2, bar_w, max(4, inner_h - 4))
            self._draw_rect_alpha(target, (15, 23, 42, 110), track_rect, border_radius=2)
            vis_ratio = min(1.0, el.content_rect[3] / el.scroll_content_h)
            thumb_h = max(12, round(track_rect.height * vis_ratio))
            scroll_ratio = el.scroll_y / el.max_scroll_y if el.max_scroll_y > 0 else 0.0
            thumb_y = track_rect.y + round((track_rect.height - thumb_h) * scroll_ratio)
            thumb_rect = Rect(track_rect.x, thumb_y, bar_w, thumb_h)
            self._draw_rect_alpha(target, (148, 163, 184, 175), thumb_rect, border_radius=2)

        if el.max_scroll_x > 0.5 and el.scroll_content_w > 0.0:
            bar_h = 4
            track_rect = Rect(inner_x + 2, inner_y + inner_h - bar_h - 2, max(4, inner_w - 4), bar_h)
            self._draw_rect_alpha(target, (15, 23, 42, 110), track_rect, border_radius=2)
            vis_ratio = min(1.0, el.content_rect[2] / el.scroll_content_w)
            thumb_w = max(12, round(track_rect.width * vis_ratio))
            scroll_ratio = el.scroll_x / el.max_scroll_x if el.max_scroll_x > 0 else 0.0
            thumb_x = track_rect.x + round((track_rect.width - thumb_w) * scroll_ratio)
            thumb_rect = Rect(thumb_x, track_rect.y, thumb_w, bar_h)
            self._draw_rect_alpha(target, (148, 163, 184, 175), thumb_rect, border_radius=2)

    def _paint_element_inner(
        self,
        target: Surface,
        el: UIElement,
        doc: UIDocument,
        viewport: tuple[float, float],
        extra_bases: tuple[Path, ...],
        offset: tuple[float, float],
        irx: int,
        iry: int,
        irw: int,
        irh: int,
    ) -> None:
        style = el.computed_style
        ox, oy = offset
        box_rect = Rect(irx, iry, irw, irh)
        cx, cy, cw, ch = el.content_rect
        content_rect = Rect(
            round(cx + ox), round(cy + oy), max(0, round(cw)), max(0, round(ch))
        )

        visible = style.visibility != "hidden"
        if visible and irw > 0 and irh > 0:
            rad = round(style.border_radius)

            if el.tag == "slider":
                self._paint_slider(target, el, doc, box_rect, content_rect, viewport)
            else:
                if style.background_color[3] > 0:
                    self._draw_rect_alpha(target, style.background_color, box_rect, border_radius=rad)

                if style.background_image is not None:
                    img_surf, fpg_ns = self._resolve_image_ref(style.background_image, doc)
                    if img_surf is not None:
                        insets = style.background_slice or fpg_ns
                        if insets is not None:
                            drawn = self._get_nine_sliced(img_surf, irw, irh, insets)
                        elif img_surf.get_size() == (irw, irh):
                            drawn = img_surf
                        else:
                            drawn = img_surf.scaled((irw, irh), smooth=False)
                        target.blit(drawn, box_rect.topleft)

                if el.tag == "progress" and content_rect.width > 0 and content_rect.height > 0:
                    ratio = max(0.0, min(1.0, el.value / el.max if el.max > 0 else 0.0))
                    fill_w = round(content_rect.width * ratio)
                    if fill_w > 0:
                        fs = el.fill_style or ComputedStyle(background_color=(99, 102, 241, 255))
                        fill_rect = Rect(
                            content_rect.x, content_rect.y, fill_w, content_rect.height
                        )
                        fill_rad = round(fs.border_radius) if fs.border_radius > 0 else max(0, rad - 1)
                        if fs.background_color[3] > 0:
                            self._draw_rect_alpha(
                                target, fs.background_color, fill_rect, border_radius=fill_rad
                            )
                        if fs.background_image is not None:
                            f_img, f_ns = self._resolve_image_ref(fs.background_image, doc)
                            if f_img is not None:
                                insets = fs.background_slice or f_ns
                                if insets is not None:
                                    drawn = self._get_nine_sliced(
                                        f_img, fill_rect.width, fill_rect.height, insets
                                    )
                                else:
                                    drawn = f_img.scaled(
                                        (fill_rect.width, fill_rect.height), smooth=False
                                    )
                                target.blit(drawn, fill_rect.topleft)

                if el.tag == "image" and el.src and content_rect.width > 0 and content_rect.height > 0:
                    ref = parse_image_ref(el.src)
                    img_surf, fpg_ns = self._resolve_image_ref(ref, doc)
                    if img_surf is not None:
                        insets = style.background_slice or fpg_ns
                        if insets is not None:
                            drawn = self._get_nine_sliced(
                                img_surf, content_rect.width, content_rect.height, insets
                            )
                        elif img_surf.get_size() == (content_rect.width, content_rect.height):
                            drawn = img_surf
                        else:
                            drawn = img_surf.scaled(
                                (content_rect.width, content_rect.height), smooth=False
                            )
                        target.blit(drawn, content_rect.topleft)

                if el.tag == "input":
                    self._paint_input(target, el, content_rect, viewport, extra_bases)
                elif el.text and content_rect.width > 0 and content_rect.height > 0:
                    max_w = None if style.white_space == "nowrap" else float(content_rect.width)
                    txt_surf = self._render_text_surface(el.text, style, max_w, viewport, extra_bases)
                    if txt_surf is not None:
                        tw, th = txt_surf.get_size()
                        if style.text_align == "center":
                            tx = content_rect.x + (content_rect.width - tw) // 2
                        elif style.text_align == "right":
                            tx = content_rect.right - tw
                        else:
                            tx = content_rect.x

                        if el.tag == "button" or style.align_items == "center":
                            ty = content_rect.y + (content_rect.height - th) // 2
                        else:
                            ty = content_rect.y

                        clips = style.overflow in ("hidden", "scroll", "auto")
                        prev_clip = target.get_clip()
                        if clips:
                            target.set_clip(prev_clip.clip(content_rect))
                        target.blit(txt_surf, (tx, ty))
                        if clips:
                            target.set_clip(prev_clip)

                bw = round(style.border_width)
                if bw > 0 and style.border_color[3] > 0:
                    self._draw_rect_alpha(
                        target, style.border_color, box_rect, width=bw, border_radius=rad
                    )

        clips_children = (
            el.is_scrollable
            or style.overflow in ("hidden", "scroll", "auto")
            or style.overflow_x in ("hidden", "scroll", "auto")
            or style.overflow_y in ("hidden", "scroll", "auto")
        )
        if el.children:
            prev_clip = target.get_clip()
            if clips_children:
                bw = round(style.border_width)
                inner_clip = Rect(
                    box_rect.x + bw,
                    box_rect.y + bw,
                    max(0, box_rect.width - 2 * bw),
                    max(0, box_rect.height - 2 * bw),
                )
                target.set_clip(prev_clip.clip(inner_clip))

            child_offset = (ox - el.scroll_x, oy - el.scroll_y) if el.is_scrollable else offset
            ordered_children = sorted(
                enumerate(el.children),
                key=lambda pair: (pair[1].computed_style.z_index, pair[0]),
            )
            for _, child in ordered_children:
                self._paint_element(target, child, doc, viewport, extra_bases, child_offset)

            if clips_children:
                target.set_clip(prev_clip)

        if visible and el.is_scrollable and irw > 0 and irh > 0:
            self._paint_scrollbars(target, el, box_rect)

    # ---- IPC Debug Box-Model Overlay ----

    @staticmethod
    def _ancestor_scroll_offset(el: UIElement) -> tuple[float, float]:
        sx, sy = 0.0, 0.0
        cur = el.parent
        while cur is not None:
            if cur.is_scrollable:
                sx += cur.scroll_x
                sy += cur.scroll_y
            cur = cur.parent
        return (sx, sy)

    def draw_highlight_overlay(self, surface: Surface, el: UIElement) -> None:
        if not el.layout_visible:
            return
        sx, sy = self._ancestor_scroll_offset(el)
        rx, ry, rw, rh = el.computed_rect
        rx -= sx
        ry -= sy
        mt, mr, mb, ml = el.resolved_margin
        cx, cy, cw, ch = el.content_rect
        cx -= sx
        cy -= sy

        if any(v > 0 for v in (mt, mr, mb, ml)):
            m_rect = Rect(
                round(rx - ml),
                round(ry - mt),
                max(0, round(rw + ml + mr)),
                max(0, round(rh + mt + mb)),
            )
            self._draw_rect_alpha(surface, (251, 146, 60, 80), m_rect)

        b_rect = Rect(round(rx), round(ry), max(0, round(rw)), max(0, round(rh)))
        self._draw_rect_alpha(surface, (74, 222, 128, 70), b_rect)

        c_rect = Rect(round(cx), round(cy), max(0, round(cw)), max(0, round(ch)))
        self._draw_rect_alpha(surface, (96, 165, 250, 90), c_rect)

        if b_rect.width > 0 and b_rect.height > 0:
            self._draw_rect_alpha(surface, (99, 102, 241, 255), b_rect, width=1)
