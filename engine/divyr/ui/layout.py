"""Pure-Python Flexbox + `position: relative|absolute` layout engine behind a `LayoutEngine` protocol."""

from __future__ import annotations

import math
from collections.abc import Callable
from dataclasses import dataclass
from typing import Protocol

from .css import ComputedStyle, Length
from .dom import UIDocument, UIElement

MeasureTextFn = Callable[[str, ComputedStyle, float | None], tuple[float, float]]
MeasureImageFn = Callable[[UIElement], tuple[float, float]]


class LayoutEngine(Protocol):
    """Pluggable layout backend protocol (default: pure-Python `FlexboxLayoutEngine`)."""

    def compute(
        self,
        doc: UIDocument,
        viewport: tuple[float, float],
        measure_text: MeasureTextFn,
        measure_image: MeasureImageFn,
    ) -> None:
        ...


@dataclass(slots=True)
class _FlexItem:
    node: UIElement
    margin_main_start: float
    margin_main_end: float
    margin_cross_start: float
    margin_cross_end: float
    base_main: float
    target_main: float
    min_main: float
    max_main: float
    min_cross: float
    max_cross: float
    cross_size: float
    cross_is_auto: bool
    flex_grow: float
    flex_shrink: float
    frozen: bool = False


def _clamp(val: float, lo: float, hi: float) -> float:
    if val < lo:
        return lo
    if val > hi:
        return hi
    return val


class FlexboxLayoutEngine:
    """Pure-Python CSS Flexbox + `position: relative|absolute` layout engine.

    Supports `px`, `%`, `vw`, `vh`, `auto` dimensions, `row`/`column` (and reversed)
    directions, `flex-wrap`, `gap`/`row-gap`/`column-gap`, `flex-grow`/`flex-shrink`/
    `flex-basis`, `justify-content`, `align-items`/`align-self`, `min-*`/`max-*` clamps,
    and `position: absolute` anchored to the containing block.
    """

    def compute(
        self,
        doc: UIDocument,
        viewport: tuple[float, float],
        measure_text: MeasureTextFn,
        measure_image: MeasureImageFn,
    ) -> None:
        self._measure_text = measure_text
        self._measure_image = measure_image
        vw = float(max(1, viewport[0]))
        vh = float(max(1, viewport[1]))
        root = doc.root
        if root is None:
            return
        if root.computed_style.display == "none":
            self._mark_hidden_subtree(root)
            return

        # Resolve root box (defaults to full logical viewport)
        rw = self._resolve_box_size(
            root.computed_style.width, vw, vw, vh, 0.0, root.computed_style.box_sizing
        )
        rh = self._resolve_box_size(
            root.computed_style.height, vh, vw, vh, 0.0, root.computed_style.box_sizing
        )
        root_w = vw if rw is None else rw
        root_h = vh if rh is None else rh
        root.resolved_margin = (0.0, 0.0, 0.0, 0.0)
        self._layout_node(
            root,
            0.0,
            0.0,
            root_w,
            root_h,
            vw,
            vh,
            definite_w=True,
            definite_h=True,
        )

    def _mark_hidden_subtree(self, node: UIElement) -> None:
        for el in node.walk():
            el.layout_visible = False
            el.computed_rect = (0.0, 0.0, 0.0, 0.0)
            el.content_rect = (0.0, 0.0, 0.0, 0.0)

    @staticmethod
    def _resolve_edges(
        style: ComputedStyle,
        parent_w: float,
        vw: float,
        vh: float,
    ) -> tuple[
        tuple[float, float, float, float],
        tuple[float, float, float, float],
        tuple[float, float, float, float],
    ]:
        # CSS resolves % margins and paddings against containing block width
        mt = style.margin_top.resolve_or_zero(parent_w, vw, vh)
        mr = style.margin_right.resolve_or_zero(parent_w, vw, vh)
        mb = style.margin_bottom.resolve_or_zero(parent_w, vw, vh)
        ml = style.margin_left.resolve_or_zero(parent_w, vw, vh)

        pt = max(0.0, style.padding_top.resolve_or_zero(parent_w, vw, vh))
        pr = max(0.0, style.padding_right.resolve_or_zero(parent_w, vw, vh))
        pb = max(0.0, style.padding_bottom.resolve_or_zero(parent_w, vw, vh))
        pl = max(0.0, style.padding_left.resolve_or_zero(parent_w, vw, vh))

        bw = max(0.0, float(style.border_width))
        return (mt, mr, mb, ml), (pt, pr, pb, pl), (bw, bw, bw, bw)

    @staticmethod
    def _resolve_box_size(
        length: Length,
        parent_inner: float,
        vw: float,
        vh: float,
        box_extra: float,
        box_sizing: str,
    ) -> float | None:
        val = length.resolve(parent_inner, vw, vh, None)
        if val is None:
            return None
        if box_sizing == "content-box":
            val += box_extra
        return max(0.0, val)

    @staticmethod
    def _resolve_min(
        length: Length,
        parent_inner: float,
        vw: float,
        vh: float,
        box_extra: float,
        box_sizing: str,
    ) -> float:
        val = length.resolve(parent_inner, vw, vh, None)
        if val is None:
            return 0.0
        if box_sizing == "content-box":
            val += box_extra
        return max(0.0, val)

    @staticmethod
    def _resolve_max(
        length: Length,
        parent_inner: float,
        vw: float,
        vh: float,
        box_extra: float,
        box_sizing: str,
    ) -> float:
        if length.is_none or length.is_auto:
            return math.inf
        val = length.resolve(parent_inner, vw, vh, None)
        if val is None:
            return math.inf
        if box_sizing == "content-box":
            val += box_extra
        return max(0.0, val)

    def _measure_intrinsic(
        self,
        el: UIElement,
        parent_w: float,
        parent_h: float,
        vw: float,
        vh: float,
        *,
        known_w: float | None = None,
    ) -> tuple[float, float]:
        """Estimate intrinsic border-box `(width, height)` for an element."""
        style = el.computed_style
        _, (pt, pr, pb, pl), (bt, br, bb, bl) = self._resolve_edges(style, parent_w, vw, vh)
        extra_w = pl + pr + bl + br
        extra_h = pt + pb + bt + bb

        def_w = known_w
        if def_w is None:
            def_w = self._resolve_box_size(style.width, parent_w, vw, vh, extra_w, style.box_sizing)
        def_h = self._resolve_box_size(style.height, parent_h, vw, vh, extra_h, style.box_sizing)

        min_w = self._resolve_min(style.min_width, parent_w, vw, vh, extra_w, style.box_sizing)
        max_w = self._resolve_max(style.max_width, parent_w, vw, vh, extra_w, style.box_sizing)
        min_h = self._resolve_min(style.min_height, parent_h, vw, vh, extra_h, style.box_sizing)
        max_h = self._resolve_max(style.max_height, parent_h, vw, vh, extra_h, style.box_sizing)

        if def_w is not None and def_h is not None:
            return (_clamp(def_w, min_w, max_w), _clamp(def_h, min_h, max_h))

        inner_w = 0.0
        inner_h = 0.0

        # Text measurement for text-bearing nodes
        if el.text:
            avail_text_w: float | None = None
            if def_w is not None:
                avail_text_w = max(1.0, def_w - extra_w)
            elif max_w < math.inf:
                avail_text_w = max(1.0, max_w - extra_w)
            tw, th = self._measure_text(el.text, style, avail_text_w)
            inner_w = max(inner_w, tw)
            inner_h = max(inner_h, th)

        if el.tag == "image":
            iw, ih = self._measure_image(el)
            inner_w = max(inner_w, iw)
            inner_h = max(inner_h, ih)
        elif el.tag == "progress":
            inner_w = max(inner_w, 80.0)
            inner_h = max(inner_h, 8.0)
        elif el.tag == "slider":
            inner_w = max(inner_w, 120.0)
            inner_h = max(inner_h, 14.0)
        elif el.tag == "input":
            sample = str(el.value) or el.placeholder or "M"
            tw, th = self._measure_text(sample, style, None)
            inner_w = max(inner_w, 120.0, tw)
            inner_h = max(inner_h, th, 16.0)

        # Flow children measurement
        flow_children = [
            c
            for c in el.children
            if c.computed_style.display != "none" and c.computed_style.position != "absolute"
        ]
        if flow_children:
            is_row = style.flex_direction in ("row", "row-reverse")
            row_gap = max(0.0, style.row_gap.resolve_or_zero(parent_h, vw, vh))
            col_gap = max(0.0, style.column_gap.resolve_or_zero(parent_w, vw, vh))
            child_parent_w = max(0.0, (def_w - extra_w) if def_w is not None else parent_w)
            child_parent_h = max(0.0, (def_h - extra_h) if def_h is not None else parent_h)

            sum_w = 0.0
            sum_h = 0.0
            max_cw = 0.0
            max_ch = 0.0
            for idx, child in enumerate(flow_children):
                cm, _, _ = self._resolve_edges(child.computed_style, child_parent_w, vw, vh)
                cmt, cmr, cmb, cml = cm
                cw, ch = self._measure_intrinsic(child, child_parent_w, child_parent_h, vw, vh)
                ow = cw + cml + cmr
                oh = ch + cmt + cmb
                if is_row:
                    sum_w += ow + (col_gap if idx > 0 else 0.0)
                    max_ch = max(max_ch, oh)
                else:
                    sum_h += oh + (row_gap if idx > 0 else 0.0)
                    max_cw = max(max_cw, ow)

            if is_row:
                inner_w = max(inner_w, sum_w)
                inner_h = max(inner_h, max_ch)
            else:
                inner_w = max(inner_w, max_cw)
                inner_h = max(inner_h, sum_h)

        out_w = def_w if def_w is not None else (inner_w + extra_w)
        out_h = def_h if def_h is not None else (inner_h + extra_h)
        return (_clamp(out_w, min_w, max_w), _clamp(out_h, min_h, max_h))

    def _layout_node(
        self,
        el: UIElement,
        x: float,
        y: float,
        w: float,
        h: float,
        vw: float,
        vh: float,
        *,
        definite_w: bool,
        definite_h: bool,
    ) -> None:
        style = el.computed_style
        el.layout_visible = True
        w = max(0.0, w)
        h = max(0.0, h)
        el.computed_rect = (x, y, w, h)

        # Resolve own padding/border relative to own width (or parent width already set on margin)
        _, (pt, pr, pb, pl), (bt, br, bb, bl) = self._resolve_edges(style, w, vw, vh)
        el.resolved_padding = (pt, pr, pb, pl)
        el.resolved_border = (bt, br, bb, bl)

        cx = x + bl + pl
        cy = y + bt + pt
        cw = max(0.0, w - bl - br - pl - pr)
        ch = max(0.0, h - bt - bb - pt - pb)
        el.content_rect = (cx, cy, cw, ch)

        if not el.children:
            return

        flow_children: list[UIElement] = []
        abs_children: list[UIElement] = []
        for child in el.children:
            if child.computed_style.display == "none":
                self._mark_hidden_subtree(child)
            elif child.computed_style.position == "absolute":
                abs_children.append(child)
            else:
                flow_children.append(child)

        if flow_children:
            self._layout_flex_children(
                el,
                flow_children,
                cx,
                cy,
                cw,
                ch,
                vw,
                vh,
                definite_w=definite_w,
                definite_h=definite_h,
            )
            max_right = 0.0
            max_bottom = 0.0
            for child in flow_children:
                crx, cry, crw, crh = child.computed_rect
                _, cmr, cmb, _ = child.resolved_margin
                max_right = max(max_right, (crx + crw + cmr) - cx)
                max_bottom = max(max_bottom, (cry + crh + cmb) - cy)
            el.scroll_content_w = max(0.0, max_right)
            el.scroll_content_h = max(0.0, max_bottom)
        else:
            el.scroll_content_w = 0.0
            el.scroll_content_h = 0.0

        # Clamp scroll offsets to valid bounds after layout
        el.scroll_x = max(0.0, min(el.scroll_x, el.max_scroll_x))
        el.scroll_y = max(0.0, min(el.scroll_y, el.max_scroll_y))

        if abs_children:
            # Containing block for absolute children is padding box of `el`
            cb_x = x + bl
            cb_y = y + bt
            cb_w = max(0.0, w - bl - br)
            cb_h = max(0.0, h - bt - bb)
            for child in abs_children:
                self._layout_absolute_child(child, cb_x, cb_y, cb_w, cb_h, pl, pt, vw, vh)

    def _layout_flex_children(
        self,
        container: UIElement,
        children: list[UIElement],
        cx: float,
        cy: float,
        cw: float,
        ch: float,
        vw: float,
        vh: float,
        *,
        definite_w: bool,
        definite_h: bool,
    ) -> None:
        style = container.computed_style
        is_row = style.flex_direction in ("row", "row-reverse")
        is_rev = style.flex_direction.endswith("-reverse")
        wrap = style.flex_wrap == "wrap"

        container_main = cw if is_row else ch
        container_cross = ch if is_row else cw
        definite_cross = definite_h if is_row else definite_w

        row_gap = max(0.0, style.row_gap.resolve_or_zero(ch, vw, vh))
        col_gap = max(0.0, style.column_gap.resolve_or_zero(cw, vw, vh))
        main_gap = col_gap if is_row else row_gap
        cross_gap = row_gap if is_row else col_gap

        # Build flex item descriptors
        items: list[_FlexItem] = []
        for child in children:
            cs = child.computed_style
            cm, cp, cb = self._resolve_edges(cs, cw, vw, vh)
            child.resolved_margin = cm
            cmt, cmr, cmb, cml = cm
            extra_w = cp[1] + cp[3] + cb[1] + cb[3]
            extra_h = cp[0] + cp[2] + cb[0] + cb[2]

            def_w = self._resolve_box_size(cs.width, cw, vw, vh, extra_w, cs.box_sizing)
            def_h = self._resolve_box_size(cs.height, ch, vw, vh, extra_h, cs.box_sizing)
            min_w = self._resolve_min(cs.min_width, cw, vw, vh, extra_w, cs.box_sizing)
            max_w = self._resolve_max(cs.max_width, cw, vw, vh, extra_w, cs.box_sizing)
            min_h = self._resolve_min(cs.min_height, ch, vw, vh, extra_h, cs.box_sizing)
            max_h = self._resolve_max(cs.max_height, ch, vw, vh, extra_h, cs.box_sizing)

            basis_raw = self._resolve_box_size(
                cs.flex_basis,
                container_main,
                vw,
                vh,
                extra_w if is_row else extra_h,
                cs.box_sizing,
            )

            intr_w, intr_h = self._measure_intrinsic(child, cw, ch, vw, vh, known_w=def_w)

            if is_row:
                base_main = basis_raw if basis_raw is not None else (def_w if def_w is not None else intr_w)
                min_main, max_main = min_w, max_w
                min_cross, max_cross = min_h, max_h
                cross_is_auto = def_h is None
                cross_size = def_h if def_h is not None else intr_h
                m_ms, m_me = cml, cmr
                m_cs, m_ce = cmt, cmb
            else:
                base_main = basis_raw if basis_raw is not None else (def_h if def_h is not None else intr_h)
                min_main, max_main = min_h, max_h
                min_cross, max_cross = min_w, max_w
                cross_is_auto = def_w is None
                cross_size = def_w if def_w is not None else intr_w
                m_ms, m_me = cmt, cmb
                m_cs, m_ce = cml, cmr

            base_main = _clamp(base_main, min_main, max_main)
            cross_size = _clamp(cross_size, min_cross, max_cross)

            items.append(
                _FlexItem(
                    node=child,
                    margin_main_start=m_ms,
                    margin_main_end=m_me,
                    margin_cross_start=m_cs,
                    margin_cross_end=m_ce,
                    base_main=base_main,
                    target_main=base_main,
                    min_main=min_main,
                    max_main=max_main,
                    min_cross=min_cross,
                    max_cross=max_cross,
                    cross_size=cross_size,
                    cross_is_auto=cross_is_auto,
                    flex_grow=cs.flex_grow,
                    flex_shrink=cs.flex_shrink,
                )
            )

        # Partition into flex lines
        lines: list[list[_FlexItem]] = []
        if not wrap or container_main <= 0.0:
            lines.append(items)
        else:
            cur_line: list[_FlexItem] = []
            used = 0.0
            for it in items:
                outer = it.base_main + it.margin_main_start + it.margin_main_end
                add_gap = main_gap if cur_line else 0.0
                if cur_line and (used + add_gap + outer) > container_main + 0.01:
                    lines.append(cur_line)
                    cur_line = [it]
                    used = outer
                else:
                    cur_line.append(it)
                    used += add_gap + outer
            if cur_line:
                lines.append(cur_line)

        # Do not shrink flex items along a scrollable main axis so content overflows naturally
        scroll_main = (
            style.overflow_x in ("scroll", "auto")
            if is_row
            else (container.tag == "scroll" or style.overflow_y in ("scroll", "auto"))
        )

        # Resolve flexible lengths per line (with iterative min/max clamping)
        line_cross_sizes: list[float] = []
        for line in lines:
            self._resolve_line_flex(line, container_main, main_gap, allow_shrink=not scroll_main)

            # Re-measure text-wrapping height if row item width changed
            if is_row:
                for it in line:
                    if it.cross_is_auto and it.node.text:
                        _, intr_h = self._measure_intrinsic(
                            it.node, cw, ch, vw, vh, known_w=it.target_main
                        )
                        it.cross_size = _clamp(intr_h, it.min_cross, it.max_cross)

            max_line_cross = 0.0
            for it in line:
                max_line_cross = max(
                    max_line_cross, it.cross_size + it.margin_cross_start + it.margin_cross_end
                )
            line_cross_sizes.append(max_line_cross)

        # Single line in definite cross-size container expands to container_cross
        if len(lines) == 1 and definite_cross and container_cross > 0.0:
            line_cross_sizes[0] = container_cross

        # Position items line by line
        cross_cursor = 0.0
        for line_idx, line in enumerate(lines):
            line_cross = line_cross_sizes[line_idx]
            n = len(line)
            total_items_main = sum(
                it.target_main + it.margin_main_start + it.margin_main_end for it in line
            )
            total_gaps = main_gap * max(0, n - 1)
            remaining = container_main - total_items_main - total_gaps

            jc = style.justify_content
            start_offset = 0.0
            between_extra = 0.0

            if remaining > 0.0:
                if jc == "center":
                    start_offset = remaining * 0.5
                elif jc == "flex-end":
                    start_offset = remaining
                elif jc == "space-between":
                    if n > 1:
                        between_extra = remaining / (n - 1)
                elif jc == "space-around":
                    if n > 0:
                        slot = remaining / n
                        start_offset = slot * 0.5
                        between_extra = slot
                elif jc == "space-evenly" and n > 0:
                    slot = remaining / (n + 1)
                    start_offset = slot
                    between_extra = slot
            elif remaining < 0.0:
                if jc == "center":
                    start_offset = remaining * 0.5
                elif jc == "flex-end":
                    start_offset = remaining

            ordered_line = list(reversed(line)) if is_rev else line
            main_cursor = start_offset

            for item_idx, it in enumerate(ordered_line):
                if item_idx > 0:
                    main_cursor += main_gap + between_extra

                align = it.node.computed_style.align_self
                if align == "auto":
                    align = style.align_items

                cross_avail = max(0.0, line_cross - it.margin_cross_start - it.margin_cross_end)
                item_cross = it.cross_size
                if align == "stretch" and it.cross_is_auto:
                    item_cross = _clamp(cross_avail, it.min_cross, it.max_cross)

                if align == "center":
                    cross_off = it.margin_cross_start + (cross_avail - item_cross) * 0.5
                elif align == "flex-end":
                    cross_off = line_cross - it.margin_cross_end - item_cross
                else:
                    cross_off = it.margin_cross_start

                main_pos = main_cursor + it.margin_main_start
                main_cursor += it.margin_main_start + it.target_main + it.margin_main_end

                if is_row:
                    ix = cx + main_pos
                    iy = cy + cross_cursor + cross_off
                    iw = it.target_main
                    ih = item_cross
                else:
                    ix = cx + cross_cursor + cross_off
                    iy = cy + main_pos
                    iw = item_cross
                    ih = it.target_main

                # Apply `position: relative` visual offsets (does not shift siblings)
                cs = it.node.computed_style
                if cs.position == "relative":
                    off_l = cs.left.resolve(cw, vw, vh, None)
                    off_r = cs.right.resolve(cw, vw, vh, None)
                    off_t = cs.top.resolve(ch, vw, vh, None)
                    off_b = cs.bottom.resolve(ch, vw, vh, None)
                    if off_l is not None:
                        ix += off_l
                    elif off_r is not None:
                        ix -= off_r
                    if off_t is not None:
                        iy += off_t
                    elif off_b is not None:
                        iy -= off_b

                self._layout_node(
                    it.node,
                    ix,
                    iy,
                    iw,
                    ih,
                    vw,
                    vh,
                    definite_w=True,
                    definite_h=True,
                )

            cross_cursor += line_cross + cross_gap

    @staticmethod
    def _resolve_line_flex(
        line: list[_FlexItem],
        container_main: float,
        main_gap: float,
        *,
        allow_shrink: bool = True,
    ) -> None:
        n = len(line)
        if n == 0:
            return
        total_gaps = main_gap * max(0, n - 1)
        initial_used = (
            sum(it.base_main + it.margin_main_start + it.margin_main_end for it in line)
            + total_gaps
        )
        growing = container_main > initial_used
        if not growing and not allow_shrink:
            for it in line:
                it.frozen = True
                it.target_main = _clamp(it.base_main, it.min_main, it.max_main)
            return

        # Freeze inflexible items up front
        for it in line:
            if (growing and it.flex_grow <= 0.0) or (not growing and it.flex_shrink <= 0.0):
                it.frozen = True
                it.target_main = _clamp(it.base_main, it.min_main, it.max_main)
            else:
                it.frozen = False
                it.target_main = it.base_main

        # Iterative CSS Flexbox distribute-and-freeze loop
        for _ in range(n + 1):
            unfrozen = [it for it in line if not it.frozen]
            if not unfrozen:
                break

            used = (
                sum(
                    (it.target_main if it.frozen else it.base_main)
                    + it.margin_main_start
                    + it.margin_main_end
                    for it in line
                )
                + total_gaps
            )
            free_space = container_main - used

            if growing and free_space > 0.0:
                total_grow = sum(it.flex_grow for it in unfrozen)
                if total_grow <= 0.0:
                    break
                any_clamped = False
                for it in unfrozen:
                    raw = it.base_main + free_space * (it.flex_grow / total_grow)
                    clamped = _clamp(raw, it.min_main, it.max_main)
                    it.target_main = clamped
                    if abs(clamped - raw) > 1e-4:
                        it.frozen = True
                        any_clamped = True
                if not any_clamped:
                    break
            elif not growing and free_space < 0.0:
                total_scaled = sum(it.flex_shrink * max(1.0, it.base_main) for it in unfrozen)
                if total_scaled <= 0.0:
                    break
                any_clamped = False
                for it in unfrozen:
                    weight = it.flex_shrink * max(1.0, it.base_main)
                    raw = it.base_main + free_space * (weight / total_scaled)
                    clamped = _clamp(raw, it.min_main, it.max_main)
                    it.target_main = clamped
                    if abs(clamped - raw) > 1e-4:
                        it.frozen = True
                        any_clamped = True
                if not any_clamped:
                    break
            else:
                break

    def _layout_absolute_child(
        self,
        child: UIElement,
        cb_x: float,
        cb_y: float,
        cb_w: float,
        cb_h: float,
        parent_pad_l: float,
        parent_pad_t: float,
        vw: float,
        vh: float,
    ) -> None:
        cs = child.computed_style
        cm, cp, cb = self._resolve_edges(cs, cb_w, vw, vh)
        child.resolved_margin = cm
        cmt, cmr, cmb, cml = cm
        extra_w = cp[1] + cp[3] + cb[1] + cb[3]
        extra_h = cp[0] + cp[2] + cb[0] + cb[2]

        left = cs.left.resolve(cb_w, vw, vh, None)
        right = cs.right.resolve(cb_w, vw, vh, None)
        top = cs.top.resolve(cb_h, vw, vh, None)
        bottom = cs.bottom.resolve(cb_h, vw, vh, None)

        def_w = self._resolve_box_size(cs.width, cb_w, vw, vh, extra_w, cs.box_sizing)
        def_h = self._resolve_box_size(cs.height, cb_h, vw, vh, extra_h, cs.box_sizing)
        min_w = self._resolve_min(cs.min_width, cb_w, vw, vh, extra_w, cs.box_sizing)
        max_w = self._resolve_max(cs.max_width, cb_w, vw, vh, extra_w, cs.box_sizing)
        min_h = self._resolve_min(cs.min_height, cb_h, vw, vh, extra_h, cs.box_sizing)
        max_h = self._resolve_max(cs.max_height, cb_h, vw, vh, extra_h, cs.box_sizing)

        # Resolve width
        if def_w is not None:
            w = def_w
            has_def_w = True
        elif left is not None and right is not None:
            w = max(0.0, cb_w - left - right - cml - cmr)
            has_def_w = True
        else:
            intr_w, _ = self._measure_intrinsic(child, cb_w, cb_h, vw, vh)
            w = intr_w
            has_def_w = False
        w = _clamp(w, min_w, max_w)

        # Resolve height
        if def_h is not None:
            h = def_h
            has_def_h = True
        elif top is not None and bottom is not None:
            h = max(0.0, cb_h - top - bottom - cmt - cmb)
            has_def_h = True
        else:
            _, intr_h = self._measure_intrinsic(child, cb_w, cb_h, vw, vh, known_w=w)
            h = intr_h
            has_def_h = False
        h = _clamp(h, min_h, max_h)

        # Resolve X
        if left is not None:
            ax = cb_x + left + cml
        elif right is not None:
            ax = cb_x + cb_w - right - w - cmr
        else:
            ax = cb_x + parent_pad_l + cml

        # Resolve Y
        if top is not None:
            ay = cb_y + top + cmt
        elif bottom is not None:
            ay = cb_y + cb_h - bottom - h - cmb
        else:
            ay = cb_y + parent_pad_t + cmt

        self._layout_node(
            child,
            ax,
            ay,
            w,
            h,
            vw,
            vh,
            definite_w=has_def_w,
            definite_h=has_def_h,
        )
