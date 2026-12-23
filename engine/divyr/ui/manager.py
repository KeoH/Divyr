"""UI Manager (widgets, spatial/gamepad focus nav, wheel scroll, transitions, dual space, IPC) and `UIProcess`."""

from __future__ import annotations

import math
import time
from collections.abc import Callable, Iterable
from pathlib import Path
from typing import TYPE_CHECKING, Any, Self

from ..backends.base import Surface
from ..paths import resolve_resource_path
from ..process import Process, ProcessState
from ..renderer import KEY_ENTER, KEY_SPACE
from .dom import DirtyFlags, UIDocument, UIElement, UIEvent
from .parser import UIParseError, parse_dui_file, parse_dui_string
from .renderer import UIRenderer

if TYPE_CHECKING:
    from ..fpg import Fpg
    from ..runtime import Runtime


def _key_pressed_raw(input_state: Any, name: str) -> bool:
    try:
        return bool(input_state.key_pressed(name, ignore_ui=True))
    except TypeError:
        return bool(input_state.key_pressed(name))


def _key_held_raw(input_state: Any, name: str) -> bool:
    try:
        return bool(input_state.key(name, ignore_ui=True))
    except TypeError:
        return bool(input_state.key(name))


def _paths_match(candidate: Path | str | None, query: str) -> bool:
    if candidate is None:
        return False
    cand_str = str(candidate).replace("\\", "/")
    q_norm = query.strip().replace("\\", "/")
    if not q_norm:
        return True
    if cand_str == q_norm or cand_str.endswith("/" + q_norm) or q_norm.endswith("/" + cand_str):
        return True
    try:
        cand_res = Path(candidate).resolve()
        q_path = Path(query)
        if q_path.exists() and cand_res == q_path.resolve():
            return True
        resolved_q = resolve_resource_path(query)
        if resolved_q.exists() and cand_res == resolved_q.resolve():
            return True
    except OSError:
        pass
    return False


class UIManager:
    """Manages loaded `UIDocument`s, hit-testing, widgets, spatial/gamepad nav, transitions, and IPC."""

    def __init__(self, runtime: Runtime | None = None) -> None:
        self.runtime: Runtime | None = runtime
        self.renderer: UIRenderer = UIRenderer()
        self._docs: dict[str, UIDocument] = {}
        self._doc_order: list[str] = []
        self._next_doc_seq: int = 1
        self._highlight_target: tuple[str, str] | None = None
        self._dragging_slider: tuple[UIDocument, UIElement] | None = None

        self._last_pointer_consumed: bool = False
        self._last_keyboard_consumed: bool = False
        self._frame_ui_ms_acc: float = 0.0
        self.last_ui_ms: float = 0.0

    # ---- Document Management ----

    @property
    def documents(self) -> list[UIDocument]:
        return [self._docs[did] for did in self._doc_order if did in self._docs]

    @property
    def node_count(self) -> int:
        return sum(doc.node_count for doc in self._docs.values())

    def get_document(self, doc_id: str) -> UIDocument | None:
        return self._docs.get(doc_id)

    def _logical_viewport(self) -> tuple[int, int]:
        if self.runtime is not None:
            return (max(1, int(self.runtime.width)), max(1, int(self.runtime.height)))
        return (320, 240)

    def _window_viewport(self, doc: UIDocument | None = None) -> tuple[int, int]:
        if self.runtime is not None:
            if not self.runtime.headless and self.runtime.renderer.window is not None:
                ws = self.runtime.renderer.window_size()
                return (max(1, int(ws[0])), max(1, int(ws[1])))
            if doc is not None and doc._last_viewport != (0, 0):
                return doc._last_viewport
            return self._logical_viewport()
        if doc is not None and doc._last_viewport != (0, 0):
            return doc._last_viewport
        return (320, 240)

    def _viewport_for_doc(self, doc: UIDocument) -> tuple[int, int]:
        if doc.coordinate_space == "window":
            return self._window_viewport(doc)
        return self._logical_viewport()

    def _register_doc(self, doc: UIDocument) -> UIDocument:
        self._docs[doc.doc_id] = doc
        if doc.doc_id not in self._doc_order:
            self._doc_order.append(doc.doc_id)
        self.renderer.ensure_layout(doc, self._viewport_for_doc(doc))
        return doc

    def load(
        self,
        path: str | Path,
        z: int = -500,
        owner_pid: int | None = None,
        visible: bool = True,
        *,
        coordinate_space: str = "logical",
        fpgs: dict[str, Fpg] | None = None,
        region: int = 0,
    ) -> UIDocument:
        """Load a `.dui` document from disk or bundle and register it with the manager."""
        doc_id = f"doc_{self._next_doc_seq}"
        self._next_doc_seq += 1
        doc = parse_dui_file(
            path,
            doc_id=doc_id,
            z=z,
            owner_pid=owner_pid,
            visible=visible,
            coordinate_space=coordinate_space,
        )
        doc.region = int(region)
        if fpgs:
            doc.fpgs.update(fpgs)
        return self._register_doc(doc)

    def load_string(
        self,
        source: str,
        *,
        path: str = "<memory>",
        z: int = -500,
        owner_pid: int | None = None,
        visible: bool = True,
        coordinate_space: str = "logical",
        base_dirs: Iterable[str | Path] = (),
        fpgs: dict[str, Fpg] | None = None,
        region: int = 0,
    ) -> UIDocument:
        """Parse and register a `.dui` document directly from an XML string."""
        doc_id = f"doc_{self._next_doc_seq}"
        self._next_doc_seq += 1
        doc = parse_dui_string(
            source,
            doc_id=doc_id,
            doc_path=path,
            base_dirs=base_dirs,
            z=z,
            owner_pid=owner_pid,
            visible=visible,
            coordinate_space=coordinate_space,
        )
        doc.region = int(region)
        if fpgs:
            doc.fpgs.update(fpgs)
        return self._register_doc(doc)

    def unload(self, doc_or_id: UIDocument | str) -> bool:
        doc_id = doc_or_id.doc_id if isinstance(doc_or_id, UIDocument) else str(doc_or_id)
        removed = self._docs.pop(doc_id, None)
        if removed is None:
            return False
        if doc_id in self._doc_order:
            self._doc_order.remove(doc_id)
        if self._highlight_target is not None and self._highlight_target[0] == doc_id:
            self._highlight_target = None
        if self._dragging_slider is not None and self._dragging_slider[0].doc_id == doc_id:
            self._dragging_slider = None
        return True

    def unload_for_process(self, pid: int) -> None:
        to_remove = [did for did, doc in self._docs.items() if doc.owner_pid == pid]
        for did in to_remove:
            self.unload(did)

    # ---- Process Lifecycle Integration ----

    def _doc_lifecycle_flags(self, doc: UIDocument) -> tuple[bool, bool]:
        if not doc.visible:
            return (False, False)
        if doc.owner_pid is None or self.runtime is None:
            return (True, True)
        proc = self.runtime.scheduler.get(doc.owner_pid)
        if proc is None or proc.state == ProcessState.DEAD:
            return (False, False)
        if proc.state == ProcessState.SLEEPING:
            return (False, False)
        if proc.state == ProcessState.FROZEN:
            return (True, False)
        return (True, True)

    def _sorted_docs_front_to_back(self, *, interactive_only: bool = False) -> list[UIDocument]:
        """Return docs sorted front-to-back (window-space first, then lowest DIV `z`, newest doc)."""
        items: list[tuple[int, int, int, UIDocument]] = []
        for idx, did in enumerate(self._doc_order):
            doc = self._docs.get(did)
            if doc is None:
                continue
            can_draw, can_input = self._doc_lifecycle_flags(doc)
            if interactive_only:
                if not can_input:
                    continue
            elif not can_draw:
                continue
            space_rank = 0 if doc.coordinate_space == "window" else 1
            items.append((space_rank, doc.z, -idx, doc))
        items.sort(key=lambda t: (t[0], t[1], t[2]))
        return [t[3] for t in items]

    # ---- Hit Testing & Geometry ----

    @staticmethod
    def _point_in_rect(x: float, y: float, rect: tuple[float, float, float, float]) -> bool:
        rx, ry, rw, rh = rect
        return rw > 0.0 and rh > 0.0 and (rx <= x < rx + rw) and (ry <= y < ry + rh)

    @staticmethod
    def _intersect_rects(
        a: tuple[float, float, float, float],
        b: tuple[float, float, float, float],
    ) -> tuple[float, float, float, float]:
        x1 = max(a[0], b[0])
        y1 = max(a[1], b[1])
        x2 = min(a[0] + a[2], b[0] + b[2])
        y2 = min(a[1] + a[3], b[1] + b[3])
        return (x1, y1, max(0.0, x2 - x1), max(0.0, y2 - y1))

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

    def _hit_test_node(
        self,
        el: UIElement,
        mx: float,
        my: float,
        clip_rect: tuple[float, float, float, float],
        offset: tuple[float, float] = (0.0, 0.0),
    ) -> UIElement | None:
        style = el.computed_style
        if not el.layout_visible or style.display == "none" or style.visibility == "hidden":
            return None

        ox, oy = offset
        rx, ry, rw, rh = el.computed_rect
        vis_rect = (rx + ox, ry + oy, rw, rh)
        clipped = self._intersect_rects(vis_rect, clip_rect)

        clips_children = (
            el.is_scrollable
            or style.overflow in ("hidden", "scroll", "auto")
            or style.overflow_x in ("hidden", "scroll", "auto")
            or style.overflow_y in ("hidden", "scroll", "auto")
        )
        child_clip = clip_rect
        if clips_children:
            child_clip = clipped
            if not self._point_in_rect(mx, my, child_clip):
                return None

        child_offset = (ox - el.scroll_x, oy - el.scroll_y) if el.is_scrollable else offset

        if el.children:
            ordered = sorted(
                enumerate(el.children),
                key=lambda pair: (pair[1].computed_style.z_index, pair[0]),
                reverse=True,
            )
            for _, child in ordered:
                hit = self._hit_test_node(child, mx, my, child_clip, child_offset)
                if hit is not None:
                    return hit

        if style.pointer_events != "none" and self._point_in_rect(mx, my, clipped):
            return el
        return None

    def _mouse_for_doc(self, doc: UIDocument, input_state: Any) -> tuple[float, float]:
        mx = float(getattr(input_state, "mouse_x", 0.0))
        my = float(getattr(input_state, "mouse_y", 0.0))
        if doc.coordinate_space == "window":
            wmx = getattr(input_state, "window_mouse_x", None)
            wmy = getattr(input_state, "window_mouse_y", None)
            if wmx is not None and wmy is not None:
                return (float(wmx), float(wmy))
        return (mx, my)

    def _scrub_slider_from_x(self, slider: UIElement, pointer_x: float) -> None:
        sx, _ = self._ancestor_scroll_offset(slider)
        cx, _, cw, _ = slider.content_rect
        vis_cx = cx - sx
        ratio = max(0.0, min(1.0, (pointer_x - vis_cx) / max(1.0, cw)))
        target_val = slider.min + ratio * (slider.max - slider.min)
        slider.set_slider_value(target_val, emit_change=True)

    # ---- Input & Focus Routing ----

    def process_input(self, input_state: Any) -> None:
        """Process pointer, wheel, text input, keyboard, and gamepad input against active UI."""
        t0 = time.perf_counter()
        self._frame_ui_ms_acc = 0.0
        self._last_pointer_consumed = False
        self._last_keyboard_consumed = False

        for doc in self._docs.values():
            doc.begin_input_frame()

        interactive_docs = self._sorted_docs_front_to_back(interactive_only=True)
        if not interactive_docs:
            self._dragging_slider = None
            self._frame_ui_ms_acc += (time.perf_counter() - t0) * 1000.0
            return

        doc_viewports: dict[str, tuple[int, int]] = {}
        for doc in interactive_docs:
            vp = self._viewport_for_doc(doc)
            doc_viewports[doc.doc_id] = vp
            self.renderer.ensure_layout(doc, vp)

        mouse_buttons = getattr(input_state, "mouse_buttons", (False, False, False))
        mouse_pressed = getattr(input_state, "mouse_pressed", (False, False, False))
        mouse_released = getattr(input_state, "mouse_released", set())
        mouse_wheel = getattr(input_state, "mouse_wheel", (0.0, 0.0))

        left_down = bool(mouse_buttons[0]) if mouse_buttons else False
        left_pressed = bool(mouse_pressed[0]) if mouse_pressed else False
        left_released = (
            (0 in mouse_released) if isinstance(mouse_released, (set, list, tuple)) else False
        )
        wheel_x = float(mouse_wheel[0]) if mouse_wheel else 0.0
        wheel_y = float(mouse_wheel[1]) if mouse_wheel else 0.0

        # ---- Active Slider Drag Capture ----
        if self._dragging_slider is not None:
            drag_doc, drag_slider = self._dragging_slider
            if drag_doc in interactive_docs and drag_slider.layout_visible and not drag_slider.disabled:
                dmx, _ = self._mouse_for_doc(drag_doc, input_state)
                self._last_pointer_consumed = True
                if hasattr(input_state, "pointer_consumed"):
                    input_state.pointer_consumed = True
                if left_down and not left_released:
                    self._scrub_slider_from_x(drag_slider, dmx)
                else:
                    drag_slider.active = False
                    drag_slider.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
                    self._dragging_slider = None
            else:
                self._dragging_slider = None

        # ---- Pointer Hit-Testing & Hover/Press/Click ----
        hit_doc: UIDocument | None = None
        hit_node: UIElement | None = None
        hit_pos: tuple[float, float] = (0.0, 0.0)
        for doc in interactive_docs:
            vp = doc_viewports[doc.doc_id]
            dmx, dmy = self._mouse_for_doc(doc, input_state)
            full_clip = (0.0, 0.0, float(vp[0]), float(vp[1]))
            found = self._hit_test_node(doc.root, dmx, dmy, full_clip)
            if found is not None:
                hit_doc = doc
                hit_node = found
                hit_pos = (dmx, dmy)
                break

        # Update hover states
        for doc in interactive_docs:
            dmx, dmy = self._mouse_for_doc(doc, input_state)
            new_hover = (
                hit_node
                if (doc is hit_doc and hit_node is not None and not hit_node.disabled)
                else None
            )
            prev_hover = doc.hovered_node
            if new_hover is not prev_hover:
                if prev_hover is not None:
                    prev_hover.hovered = False
                    prev_hover.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
                    prev_hover.emit(
                        UIEvent(type="mouseleave", target=prev_hover, x=dmx, y=dmy), bubble=False
                    )
                doc.hovered_node = new_hover
                if new_hover is not None:
                    new_hover.hovered = True
                    new_hover.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
                    new_hover.emit(
                        UIEvent(type="mouseenter", target=new_hover, x=dmx, y=dmy), bubble=False
                    )
                    new_hover.emit(UIEvent(type="hover", target=new_hover, x=dmx, y=dmy), bubble=True)

        # Mouse wheel scrolling on nearest scrollable ancestor under pointer
        if (wheel_x != 0.0 or wheel_y != 0.0) and hit_node is not None:
            scroll_target: UIElement | None = hit_node
            while scroll_target is not None and not scroll_target.is_scrollable:
                scroll_target = scroll_target.parent
            if scroll_target is not None:
                scroll_step = 24.0
                scroll_target.scroll_by(-wheel_y * scroll_step, wheel_x * scroll_step)
                scroll_target.emit(
                    UIEvent(
                        type="wheel",
                        target=scroll_target,
                        x=hit_pos[0],
                        y=hit_pos[1],
                        value=(wheel_x, wheel_y),
                    )
                )
                self._last_pointer_consumed = True
                if hasattr(input_state, "pointer_consumed"):
                    input_state.pointer_consumed = True

        if hit_node is not None and hit_doc is not None:
            self._last_pointer_consumed = True
            if hasattr(input_state, "pointer_consumed"):
                input_state.pointer_consumed = True

            if left_pressed and not hit_node.disabled:
                hit_node.active = True
                hit_node.pressed = True
                hit_doc.active_node = hit_node
                hit_node.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
                hit_node.emit(
                    UIEvent(type="mousedown", target=hit_node, x=hit_pos[0], y=hit_pos[1], button=0)
                )

                if hit_node.is_focusable:
                    self._focus_element(hit_doc, hit_node)
                else:
                    self._clear_all_focus()

                if hit_node.tag == "slider":
                    self._dragging_slider = (hit_doc, hit_node)
                    self._scrub_slider_from_x(hit_node, hit_pos[0])
                elif hit_node.tag == "input":
                    hit_node.caret_pos = len(str(hit_node.value))
                    hit_node._caret_timer = 0.0
                    hit_node.mark_dirty(DirtyFlags.PAINT)
        elif left_pressed and self._dragging_slider is None:
            self._clear_all_focus()

        # Release / click completion
        for doc in interactive_docs:
            act = doc.active_node
            if act is not None and (left_released or not left_down):
                dmx, dmy = self._mouse_for_doc(doc, input_state)
                act.active = False
                act.mark_dirty(DirtyFlags.STYLE | DirtyFlags.PAINT)
                act.emit(UIEvent(type="mouseup", target=act, x=dmx, y=dmy, button=0))
                if (
                    not act.disabled
                    and act.tag != "slider"
                    and hit_doc is doc
                    and hit_node is not None
                    and self._is_same_or_descendant(act, hit_node)
                ):
                    doc.record_click(act)
                    act.emit(UIEvent(type="click", target=act, x=dmx, y=dmy, button=0))
                doc.active_node = None

        # ---- Keyboard, Text Input & Gamepad Focus Navigation ----
        self._process_keyboard_and_gamepad(input_state, interactive_docs)

        self._frame_ui_ms_acc += (time.perf_counter() - t0) * 1000.0

    @staticmethod
    def _is_same_or_descendant(ancestor: UIElement, node: UIElement) -> bool:
        cur: UIElement | None = node
        while cur is not None:
            if cur is ancestor:
                return True
            cur = cur.parent
        return False

    def _clear_all_focus(self) -> None:
        for doc in self._docs.values():
            if doc.focused_node is not None:
                doc.focus(None)

    def _focus_element(self, target_doc: UIDocument, target_el: UIElement) -> None:
        for doc in self._docs.values():
            if doc is not target_doc and doc.focused_node is not None:
                doc.focus(None)
        target_doc.focus(target_el)

    def _get_focused(self, docs: list[UIDocument]) -> tuple[UIDocument | None, UIElement | None]:
        for doc in docs:
            fn = doc.focused_node
            if fn is not None:
                if fn.is_focusable:
                    return (doc, fn)
                doc.focus(None)
        return (None, None)

    def _spatial_find_neighbor(
        self,
        focused_doc: UIDocument,
        focused_el: UIElement,
        direction: str,
        focus_list: list[tuple[UIDocument, UIElement]],
    ) -> tuple[UIDocument, UIElement] | None:
        """Find next focusable element via explicit `nav-*` attribute or 2D spatial nearest search."""
        # 1. Explicit `nav-up` / `nav-down` / `nav-left` / `nav-right` attribute override
        nav_attr = focused_el.attrs.get(f"nav-{direction}", "").strip()
        if nav_attr:
            selector = nav_attr if nav_attr[0] in ("#", ".") else f"#{nav_attr}"
            target = focused_doc.query(selector)
            if target is not None and target.is_focusable:
                return (focused_doc, target)
            for doc, _ in focus_list:
                if doc is not focused_doc:
                    t2 = doc.query(selector)
                    if t2 is not None and t2.is_focusable:
                        return (doc, t2)

        # 2. Automatic 2D spatial search using visual element centers
        fsx, fsy = self._ancestor_scroll_offset(focused_el)
        frx, fry, frw, frh = focused_el.computed_rect
        fx = frx - fsx + frw * 0.5
        fy = fry - fsy + frh * 0.5

        best_score = math.inf
        best_pair: tuple[UIDocument, UIElement] | None = None

        for cand_doc, cand in focus_list:
            if cand is focused_el:
                continue
            csx, csy = self._ancestor_scroll_offset(cand)
            crx, cry, crw, crh = cand.computed_rect
            cx = crx - csx + crw * 0.5
            cy = cry - csy + crh * 0.5
            dx = cx - fx
            dy = cy - fy

            if direction == "up":
                if dy >= -1.0:
                    continue
                primary, secondary = -dy, abs(dx)
            elif direction == "down":
                if dy <= 1.0:
                    continue
                primary, secondary = dy, abs(dx)
            elif direction == "left":
                if dx >= -1.0:
                    continue
                primary, secondary = -dx, abs(dy)
            elif direction == "right":
                if dx <= 1.0:
                    continue
                primary, secondary = dx, abs(dy)
            else:
                continue

            # Favor same coordinate space and well-aligned elements along the movement axis
            space_penalty = 0.0 if cand_doc.coordinate_space == focused_doc.coordinate_space else 1000.0
            score = primary + secondary * 2.5 + space_penalty
            if score < best_score:
                best_score = score
                best_pair = (cand_doc, cand)

        return best_pair

    def _consume_keyboard(self, input_state: Any) -> None:
        self._last_keyboard_consumed = True
        if hasattr(input_state, "keyboard_consumed"):
            input_state.keyboard_consumed = True

    def _handle_text_input(
        self,
        input_state: Any,
        focused_doc: UIDocument,
        inp_el: UIElement,
        gp_pressed: set[str],
    ) -> bool:
        """Handle keyboard/text editing for a focused `<input>`. Returns True if fully handled."""
        self._consume_keyboard(input_state)

        # Escape or gamepad cancel blurs `<input>`
        if _key_pressed_raw(input_state, "esc") or "cancel" in gp_pressed:
            focused_doc.focus(None)
            return True

        # Allow Tab / Up / Down to navigate out of the text input
        if _key_pressed_raw(input_state, "tab") or _key_pressed_raw(input_state, "up") or _key_pressed_raw(
            input_state, "down"
        ) or ("up" in gp_pressed) or ("down" in gp_pressed):
            return False

        val = str(inp_el.value)
        pos = max(0, min(inp_el.caret_pos, len(val)))
        changed = False
        moved = False

        # Text insertion from `input_state.text_input`
        raw_text = str(getattr(input_state, "text_input", "") or "")
        if raw_text:
            clean = "".join(ch for ch in raw_text if ord(ch) >= 32)
            if clean:
                ml = inp_el.maxlength
                if ml is not None:
                    room = max(0, ml - len(val))
                    clean = clean[:room]
                if clean:
                    val = val[:pos] + clean + val[pos:]
                    pos += len(clean)
                    changed = True

        # Editing & caret keys
        if _key_pressed_raw(input_state, "backspace"):
            if pos > 0:
                val = val[: pos - 1] + val[pos:]
                pos -= 1
                changed = True
        elif _key_pressed_raw(input_state, "delete"):
            if pos < len(val):
                val = val[:pos] + val[pos + 1 :]
                changed = True
        elif _key_pressed_raw(input_state, "left"):
            if pos > 0:
                pos -= 1
                moved = True
        elif _key_pressed_raw(input_state, "right"):
            if pos < len(val):
                pos += 1
                moved = True
        elif _key_pressed_raw(input_state, "home"):
            if pos != 0:
                pos = 0
                moved = True
        elif _key_pressed_raw(input_state, "end") and pos != len(val):
            pos = len(val)
            moved = True

        if changed:
            inp_el.caret_pos = pos
            inp_el._caret_timer = 0.0
            inp_el.value = val
            inp_el.emit(UIEvent(type="change", target=inp_el, value=inp_el.value))
        elif moved:
            inp_el.caret_pos = pos
            inp_el._caret_timer = 0.0
            inp_el.mark_dirty(DirtyFlags.PAINT)

        # Submit on Enter or gamepad confirm
        if _key_pressed_raw(input_state, "enter") or "confirm" in gp_pressed:
            inp_el.submitted = True
            inp_el.emit(
                UIEvent(
                    type="submit",
                    target=inp_el,
                    key=KEY_ENTER,
                    value=inp_el.value,
                )
            )

        return True

    def _process_keyboard_and_gamepad(
        self,
        input_state: Any,
        interactive_docs: list[UIDocument],
    ) -> None:
        focus_list: list[tuple[UIDocument, UIElement]] = []
        for doc in interactive_docs:
            for el in doc.focusable_elements():
                focus_list.append((doc, el))

        gp_raw = getattr(input_state, "gamepad_pressed", set())
        gp_pressed: set[str] = set(gp_raw) if gp_raw else set()

        focused_doc, focused_el = self._get_focused(interactive_docs)

        # 1. Focused `<input>` consumes text & editing keys first
        if (
            focused_doc is not None
            and focused_el is not None
            and focused_el.tag == "input"
            and self._handle_text_input(input_state, focused_doc, focused_el, gp_pressed)
        ):
            return

        if not focus_list:
            return

        # 2. Focused `<slider>` handles Left/Right stepping (keyboard or gamepad D-pad)
        if focused_el is not None and focused_el.tag == "slider":
            step_dir = 0
            if _key_pressed_raw(input_state, "left") or "left" in gp_pressed:
                step_dir = -1
            elif _key_pressed_raw(input_state, "right") or "right" in gp_pressed:
                step_dir = 1
            if step_dir != 0:
                step_amt = focused_el.step if focused_el.step > 0.0 else (focused_el.max - focused_el.min) / 20.0
                focused_el.set_slider_value(float(focused_el.value) + step_dir * step_amt, emit_change=True)
                self._consume_keyboard(input_state)
                return

        # 3. Tab / Shift+Tab linear focus traversal
        tab_pressed = _key_pressed_raw(input_state, "tab")
        shift_held = _key_held_raw(input_state, "lshift") or _key_held_raw(input_state, "rshift")
        if tab_pressed:
            step = -1 if shift_held else 1
            if focused_el is None:
                target_doc, target_el = focus_list[0 if step > 0 else -1]
            else:
                cur_idx = next((i for i, (_, el) in enumerate(focus_list) if el is focused_el), 0)
                target_doc, target_el = focus_list[(cur_idx + step) % len(focus_list)]
            self._focus_element(target_doc, target_el)
            self._consume_keyboard(input_state)
            return

        # 4. 2D Spatial focus navigation (keyboard arrows + gamepad D-pad/stick edges)
        nav_dir: str | None = None
        if _key_pressed_raw(input_state, "up") or "up" in gp_pressed:
            nav_dir = "up"
        elif _key_pressed_raw(input_state, "down") or "down" in gp_pressed:
            nav_dir = "down"
        elif _key_pressed_raw(input_state, "left") or "left" in gp_pressed:
            nav_dir = "left"
        elif _key_pressed_raw(input_state, "right") or "right" in gp_pressed:
            nav_dir = "right"

        if nav_dir is not None:
            if focused_el is None or focused_doc is None:
                # Only auto-focus on gamepad D-pad if nothing focused (keeps arrow keys free for gameplay!)
                if nav_dir in gp_pressed:
                    self._focus_element(focus_list[0][0], focus_list[0][1])
                    self._consume_keyboard(input_state)
                return

            neighbor = self._spatial_find_neighbor(focused_doc, focused_el, nav_dir, focus_list)
            if neighbor is not None:
                self._focus_element(neighbor[0], neighbor[1])
            else:
                # Graceful linear fallback when no neighbor exists in that direction
                step = 1 if nav_dir in ("down", "right") else -1
                cur_idx = next((i for i, (_, el) in enumerate(focus_list) if el is focused_el), 0)
                target_doc, target_el = focus_list[(cur_idx + step) % len(focus_list)]
                self._focus_element(target_doc, target_el)
            self._consume_keyboard(input_state)
            return

        # 5. Gamepad cancel blurs focus
        if focused_doc is not None and focused_el is not None and "cancel" in gp_pressed:
            focused_doc.focus(None)
            self._consume_keyboard(input_state)
            return

        # 6. Confirm / activate focused element (`Enter` / `Space` / gamepad `"confirm"`)
        enter_pressed = _key_pressed_raw(input_state, "enter")
        space_pressed = _key_pressed_raw(input_state, "space")
        gp_confirm = "confirm" in gp_pressed
        if focused_el is not None and focused_doc is not None and (enter_pressed or space_pressed or gp_confirm):
            key_code = KEY_ENTER if (enter_pressed or gp_confirm) else KEY_SPACE
            rx, ry, rw, rh = focused_el.computed_rect
            focused_doc.record_click(focused_el)
            focused_el.emit(
                UIEvent(
                    type="click",
                    target=focused_el,
                    x=rx + rw * 0.5,
                    y=ry + rh * 0.5,
                    key=key_code,
                )
            )
            self._consume_keyboard(input_state)

    def wants_mouse(self) -> bool:
        """True if UI consumed pointer input on the current frame."""
        return self._last_pointer_consumed

    def wants_keyboard(self) -> bool:
        """True if UI consumed keyboard input on the current frame."""
        return self._last_keyboard_consumed

    def wants_text_input(self) -> bool:
        """True whenever an `<input>` element currently holds keyboard focus."""
        for doc in self._sorted_docs_front_to_back(interactive_only=True):
            fn = doc.focused_node
            if fn is not None and fn.tag == "input" and not fn.disabled and fn.layout_visible:
                return True
        return False

    # ---- Bindings, Transitions & Drawing ----

    def sync_bindings(self, dt: float = 0.0) -> None:
        """Evaluate pull data bindings and advance CSS transitions by `dt` seconds."""
        t0 = time.perf_counter()
        for doc in self._docs.values():
            doc.sync_bindings()
            if dt > 0.0:
                doc.step_transitions(dt)
        self._frame_ui_ms_acc += (time.perf_counter() - t0) * 1000.0

    def update(self, dt: float = 0.0) -> None:
        """Alias for `sync_bindings(dt)` advancing bindings and CSS transitions."""
        self.sync_bindings(dt)

    def _collect_draw_items(
        self,
        size: tuple[int, int],
        *,
        coordinate_space: str,
    ) -> list[tuple[int, Callable[[Surface], None]]]:
        vw = max(1, int(size[0]))
        vh = max(1, int(size[1]))
        items: list[tuple[int, Callable[[Surface], None]]] = []

        render_ms_box = [self._frame_ui_ms_acc]
        if coordinate_space == "logical":
            self.last_ui_ms = render_ms_box[0]

        for did in self._doc_order:
            doc = self._docs.get(did)
            if doc is None or doc.coordinate_space != coordinate_space:
                continue
            can_draw, _ = self._doc_lifecycle_flags(doc)
            if not can_draw:
                continue

            def _make_draw(d: UIDocument) -> Callable[[Surface], None]:
                def _draw(surface: Surface) -> None:
                    t0 = time.perf_counter()
                    cached = self.renderer.render_document(d, (vw, vh))
                    prev_clip = surface.get_clip()
                    if coordinate_space == "logical" and self.runtime is not None and d.region != 0:
                        surface.set_clip(self.runtime.renderer.get_region_rect(d.region))
                    else:
                        surface.set_clip(None)
                    surface.blit(cached, (0, 0))

                    if (
                        self._highlight_target is not None
                        and self._highlight_target[0] == d.doc_id
                    ):
                        hl_node = d.get_node(self._highlight_target[1])
                        if hl_node is not None:
                            self.renderer.draw_highlight_overlay(surface, hl_node)

                    surface.set_clip(prev_clip)
                    elapsed_ms = (time.perf_counter() - t0) * 1000.0
                    render_ms_box[0] += elapsed_ms
                    self.last_ui_ms = max(self.last_ui_ms, render_ms_box[0])

                return _draw

            items.append((doc.z, _make_draw(doc)))

        return items

    def get_draw_items(
        self,
        canvas_size: tuple[int, int],
    ) -> list[tuple[int, Callable[[Surface], None]]]:
        """Return `(z, draw_fn(surface))` items for `coordinate_space == 'logical'` documents."""
        return self._collect_draw_items(canvas_size, coordinate_space="logical")

    def get_window_draw_items(
        self,
        window_size: tuple[int, int],
    ) -> list[tuple[int, Callable[[Surface], None]]]:
        """Return `(z, draw_fn(surface))` items for `coordinate_space == 'window'` documents."""
        return self._collect_draw_items(window_size, coordinate_space="window")

    # ---- IPC v1.1 + Phase 3 Helpers ----

    def get_ipc_tree(self, doc_id: str | None = None) -> dict[str, Any]:
        frame_num = self.runtime.scheduler.frame_number if self.runtime is not None else 0
        docs_out: list[dict[str, Any]] = []

        target_ids = [doc_id] if doc_id is not None else list(self._doc_order)
        for did in target_ids:
            if did is None:
                continue
            doc = self._docs.get(did)
            if doc is None:
                continue
            self.renderer.ensure_layout(doc, self._viewport_for_doc(doc))
            docs_out.append(doc.to_ipc_summary())

        return {
            "frame_number": int(frame_num),
            "documents": docs_out,
        }

    def get_ipc_node_detail(self, doc_id: str, node_id: str) -> dict[str, Any] | None:
        doc = self._docs.get(doc_id)
        if doc is None:
            return None
        node = doc.get_node(node_id)
        if node is None:
            return None
        self.renderer.ensure_layout(doc, self._viewport_for_doc(doc))
        return node.to_ipc_detail(doc_id)

    def reload_ui(self, path: str | None = None) -> dict[str, Any]:
        reloaded: list[str] = []
        errors: list[dict[str, Any]] = []

        self.renderer.clear_caches()

        for did in list(self._doc_order):
            doc = self._docs.get(did)
            if doc is None:
                continue
            if doc.source_path is None or not doc.source_path.is_file():
                continue

            if path is not None:
                matches = _paths_match(doc.source_path, path) or _paths_match(doc.path, path)
                if not matches:
                    matches = any(_paths_match(lp, path) for lp in doc.linked_stylesheet_paths)
                if not matches:
                    continue

            try:
                fresh = parse_dui_file(
                    doc.source_path,
                    doc_id=doc.doc_id,
                    z=doc.z,
                    owner_pid=doc.owner_pid,
                    visible=doc.visible,
                    coordinate_space=doc.coordinate_space,
                )
            except UIParseError as exc:
                errors.append(exc.to_ipc_error())
                continue
            except OSError as exc:
                errors.append(
                    {
                        "file": str(doc.source_path),
                        "line": None,
                        "col": None,
                        "message": str(exc),
                    }
                )
                continue

            fresh.path = doc.path
            fresh.region = doc.region
            fresh.fpgs = dict(doc.fpgs)
            fresh._binding_source = doc._binding_source
            fresh._binding_overrides = dict(doc._binding_overrides)
            fresh.sync_bindings()
            self.renderer.ensure_layout(fresh, self._viewport_for_doc(fresh))
            self._docs[did] = fresh
            reloaded.append(doc.path or str(doc.source_path))

        return {
            "ok": len(errors) == 0,
            "reloaded": reloaded,
            "errors": errors,
        }

    def set_ipc_inline_style(
        self,
        doc_id: str,
        node_id: str,
        properties: dict[str, str],
    ) -> dict[str, Any] | None:
        doc = self._docs.get(doc_id)
        if doc is None:
            return None
        node = doc.get_node(node_id)
        if node is None:
            return None

        for key, value in properties.items():
            k = key if key.startswith("--") else key.strip().lower()
            v = str(value).strip()
            if not v:
                node.inline_style.pop(k, None)
            else:
                node.inline_style[k] = v

        node.mark_dirty(DirtyFlags.ALL)
        self.renderer.ensure_layout(doc, self._viewport_for_doc(doc))
        rx, ry, rw, rh = node.computed_rect
        return {
            "ok": True,
            "rect": [round(rx, 2), round(ry, 2), round(rw, 2), round(rh, 2)],
        }

    def set_highlight_node(self, doc_id: str | None, node_id: str | None) -> bool:
        if doc_id is None or node_id is None:
            self._highlight_target = None
            return True
        doc = self._docs.get(doc_id)
        if doc is None or doc.get_node(node_id) is None:
            return False
        self._highlight_target = (doc_id, node_id)
        return True


class UIProcess(Process):
    """DIV-style `Process` subclass that owns a `UIDocument` tied to its lifecycle signals."""

    ui: UIDocument | None

    def __new__(cls, *args: Any, **kwargs: Any) -> Self:
        instance = super().__new__(cls, *args, **kwargs)
        instance.ui = None
        return instance

    def load_ui(
        self,
        path: str | Path,
        z: int = -500,
        *,
        visible: bool = True,
        coordinate_space: str = "logical",
        fpgs: dict[str, Fpg] | None = None,
        region: int = 0,
    ) -> UIDocument:
        """Load a `.dui` file owned by this process and assign it to `self.ui`."""
        from ..runtime import get_runtime

        rt = get_runtime()
        if rt is None:
            raise RuntimeError("UIProcess.load_ui() requires an active Divyr Runtime")
        if self.ui is not None:
            rt.ui_manager.unload(self.ui)
        self.ui = rt.ui_manager.load(
            path,
            z=z,
            owner_pid=self.id,
            visible=visible,
            coordinate_space=coordinate_space,
            fpgs=fpgs,
            region=region,
        )
        return self.ui

    def unload_ui(self) -> bool:
        if self.ui is None:
            return False
        from ..runtime import get_runtime

        doc = self.ui
        self.ui = None
        rt = get_runtime()
        if rt is not None and hasattr(rt, "ui_manager"):
            return rt.ui_manager.unload(doc)
        return False

    def on_kill(self) -> None:
        self.unload_ui()
