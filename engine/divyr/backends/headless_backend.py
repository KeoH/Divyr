"""100% CPU/Pillow headless backend (zero OpenGL, zero display server, instant deterministic pytest)."""

from __future__ import annotations

from pathlib import Path
from typing import TYPE_CHECKING, Any

from .base import Rect, SoundHandle, Surface

if TYPE_CHECKING:
    from ..collision3d import CollisionSystem3D
    from ..process import Process
    from ..renderer import InputState, TransformCache
    from ..scene3d import Scene3D
    from ..scroll import ScrollManager
    from ..text import TextManager
    from ..ui.manager import UIManager


class HeadlessBackend:
    """Pure-CPU Pillow backend for `--headless` CLI runs, CI smoke tests, and unit tests."""

    name: str = "headless"

    def __init__(
        self,
        width: int = 320,
        height: int = 240,
        scale: int = 2,
        smooth_scale: bool = False,
    ) -> None:
        self.logical_width = max(1, int(width))
        self.logical_height = max(1, int(height))
        self.scale = max(1, int(scale))
        self.smooth_scale = bool(smooth_scale)
        self.canvas: Surface | None = None
        self.window: Surface | None = None
        self.last_draw_calls: int = 0
        self.last_triangles: int = 0
        self._initialized = False
        self._cursor_locked = False
        self._text_input_enabled = False

    def init(self) -> None:
        if self._initialized:
            return
        self.canvas = Surface((self.logical_width, self.logical_height), (0, 0, 0, 255))
        self._initialized = True

    def shutdown(self) -> None:
        self._initialized = False

    def window_size(self) -> tuple[int, int]:
        if self.window is not None:
            return self.window.get_size()
        return (self.logical_width * self.scale, self.logical_height * self.scale)

    def poll_input(self, input_state: InputState, logical_size: tuple[int, int]) -> None:
        input_state.begin_frame(
            events=None,
            window_size=self.window_size(),
            logical_size=logical_size,
        )

    def set_cursor_locked(self, locked: bool) -> None:
        self._cursor_locked = bool(locked)

    def set_text_input_enabled(self, enabled: bool) -> None:
        self._text_input_enabled = bool(enabled)

    def _draw_window_ui(
        self,
        target: Surface,
        size: tuple[int, int],
        ui_manager: UIManager | None,
    ) -> None:
        if ui_manager is None or not hasattr(ui_manager, "get_window_draw_items"):
            return
        raw_items = ui_manager.get_window_draw_items(size)
        if not raw_items:
            return
        ordered = sorted(
            ((int(item[0]), idx, item[1]) for idx, item in enumerate(raw_items)),
            key=lambda entry: (-entry[0], entry[1]),
        )
        for _z, _idx, draw_fn in ordered:
            target.set_clip(None)
            draw_fn(target)
        target.set_clip(None)

    def render_frame(
        self,
        processes: list[Process],
        scroll_manager: ScrollManager | None = None,
        text_manager: TextManager | None = None,
        ui_manager: UIManager | None = None,
        scene_3d: Scene3D | None = None,
        collision_3d: CollisionSystem3D | None = None,
        regions: dict[int, Rect] | None = None,
        clear_color: tuple[int, int, int] = (15, 17, 26),
        transform_cache: TransformCache | None = None,
        vfx: Any = None,
        lighting_2d: Any = None,
    ) -> None:
        from ..process3d import Process3D

        if not self._initialized or self.canvas is None:
            self.init()
        assert self.canvas is not None

        regs = regions or {0: Rect(0, 0, self.logical_width, self.logical_height)}
        self.canvas.set_clip(None)
        self.canvas.fill(clear_color)

        draw_calls = 0
        triangles = 0

        # Partition 3D vs 2D processes
        procs_3d: list[Process3D] = []
        procs_2d: list[Process] = []
        for p in processes:
            if isinstance(p, Process3D):
                procs_3d.append(p)
            else:
                procs_2d.append(p)

        # 0. Headless 3D telemetry pass (validates models/billboards/blob shadows without GL)
        if scene_3d is not None and (procs_3d or scene_3d.active_camera is not None):
            for p3 in procs_3d:
                if not p3.visible or p3.alpha <= 0:
                    continue
                if p3.sprite_mode is not None:
                    fpg_obj = p3.resolve_fpg()
                    if fpg_obj is not None and p3.graph is not None and fpg_obj.get(p3.graph) is not None:
                        draw_calls += 1
                        triangles += 2
                        if p3.blob_shadow and collision_3d is not None:
                            gy = collision_3d.ground_height_below(
                                p3.x,
                                p3.y,
                                p3.z,
                                max_distance=p3.blob_shadow_max_dist,
                                ignore=p3,
                            )
                            if gy is not None:
                                draw_calls += 1
                                triangles += 16
                elif p3.model is not None or p3.mesh is not None:
                    draw_calls += 1
                    if p3.mesh is not None:
                        triangles += int(p3.mesh.triangle_count)
                    elif hasattr(p3.model, "triangle_count"):
                        triangles += int(getattr(p3.model, "triangle_count", 0))

        # 1. Scroll backgrounds & tilemaps
        if scroll_manager is not None:
            scroll_manager.render(self.canvas, regs)
            draw_calls += len(scroll_manager.iter_scrolls())

        # 2. Collect logical UI draw items
        world_ui_items: list[tuple[int, int, Any]] = []
        overlay_ui_items: list[tuple[int, int, Any]] = []
        if ui_manager is not None:
            raw_items = ui_manager.get_draw_items((self.logical_width, self.logical_height))
            for idx, item in enumerate(raw_items):
                ui_z = int(item[0])
                draw_fn = item[1]
                if ui_z < -1000:
                    overlay_ui_items.append((ui_z, idx, draw_fn))
                else:
                    world_ui_items.append((ui_z, idx, draw_fn))

        # 3. Sort 2D processes + logical UI by DIV Z descending (higher z back, lower z front)
        draw_queue: list[tuple[int, int, int, int, Any]] = [
            (-int(p.z), 0, p.id, 0, p) for p in procs_2d
        ]
        for ui_z, idx, draw_fn in world_ui_items:
            draw_queue.append((-ui_z, 1, idx, 1, draw_fn))
        draw_queue.sort(key=lambda entry: (entry[0], entry[1], entry[2]))

        for _neg_z, _kprio, _tid, kind, payload in draw_queue:
            if kind == 1:
                self.canvas.set_clip(None)
                payload(self.canvas)
                draw_calls += 1
                continue

            proc: Process = payload
            if not getattr(proc, "visible", True) or proc.graph is None or proc.graph == 0 or proc.alpha <= 0 or proc.size <= 0:
                continue
            fpg_obj = proc.resolve_fpg()
            if fpg_obj is None:
                continue
            sprite = fpg_obj.get(proc.graph)
            if sprite is None:
                continue

            cam_offset = (0.0, 0.0)
            if proc.scroll_id is not None and scroll_manager is not None:
                scroll_obj = scroll_manager.get(proc.scroll_id)
                if scroll_obj is not None:
                    cam_offset = (scroll_obj.camera.render_x, scroll_obj.camera.render_y)

            if vfx is not None and vfx.global_shake.active:
                cam_offset = (
                    cam_offset[0] - vfx.global_shake.offset_x,
                    cam_offset[1] - vfx.global_shake.offset_y,
                )

            if transform_cache is not None:
                cached = transform_cache.get_transformed(
                    fpg_id=fpg_obj.id,
                    sprite=sprite,
                    angle=proc.angle,
                    size=proc.size,
                    flags=proc.flags,
                    need_mask=False,
                )
                surf = cached.surface
                cx_off = cached.center_offset_x
                cy_off = cached.center_offset_y
            else:
                surf = sprite.surface
                px, py = sprite.get_control_point(0)
                cx_off = (sprite.width / 2.0) - px
                cy_off = (sprite.height / 2.0) - py

            screen_x = proc.x - cam_offset[0]
            screen_y = proc.y - cam_offset[1]
            sw, sh = surf.get_size()
            blit_x = screen_x + cx_off - (sw / 2.0)
            blit_y = screen_y + cy_off - (sh / 2.0)

            clip_rect = regs.get(proc.region, regs[0])
            self.canvas.set_clip(clip_rect)

            alpha = max(0, min(255, int(proc.alpha)))
            need_copy = alpha < 255 or getattr(proc, "_flash_frames", 0) > 0 or getattr(proc, "_palette_map", None)
            if need_copy:
                surf = surf.copy()
                pal = getattr(proc, "_palette_map", None)
                if pal:
                    px_data = surf.image.load()
                    for yy in range(surf.height):
                        for xx in range(surf.width):
                            r0, g0, b0, a0 = px_data[xx, yy]
                            if a0 > 0 and (r0, g0, b0) in pal:
                                nr, ng, nb = pal[(r0, g0, b0)]
                                px_data[xx, yy] = (nr, ng, nb, a0)
                if getattr(proc, "_flash_frames", 0) > 0:
                    fc = getattr(proc, "_flash_color", (255, 255, 255))
                    px_data = surf.image.load()
                    for yy in range(surf.height):
                        for xx in range(surf.width):
                            _r0, _g0, _b0, a0 = px_data[xx, yy]
                            if a0 > 0:
                                px_data[xx, yy] = (fc[0], fc[1], fc[2], a0)
                if alpha < 255:
                    surf.multiply_alpha(alpha)

            self.canvas.blit(surf, (round(blit_x), round(blit_y)))
            draw_calls += 1
            triangles += 2

        # 3b. Render pooled particles, trails, afterimages, and telegraphs
        if vfx is not None:
            self.canvas.set_clip(None)
            for dec in vfx.telegraphs:
                if not dec.active:
                    continue
                if dec.mode == "2d":
                    rad = max(2, round(dec.radius * max(0.1, dec.progress)))
                    r = Rect(round(dec.x) - rad, round(dec.y) - rad, rad * 2, rad * 2)
                    self.canvas.draw_rect((dec.color[0], dec.color[1], dec.color[2], dec.fill_alpha), r)
                draw_calls += 1
                triangles += 4
            for gh in vfx.afterimages:
                if gh.active:
                    draw_calls += 1
                    triangles += 2
            for trail in vfx.trails:
                pts = trail.iter_points()
                if len(pts) >= 2:
                    if trail.mode == "2d":
                        for pt in pts:
                            age_ratio = max(0.0, min(1.0, pt.age / max(1e-5, pt.lifetime)))
                            w, col, alpha = trail.sample_style(age_ratio)
                            sz = max(1, round(w))
                            r = Rect(round(pt.x) - sz // 2, round(pt.y) - sz // 2, sz, sz)
                            self.canvas.draw_rect((col[0], col[1], col[2], alpha), r)
                    draw_calls += len(pts) - 1
                    triangles += (len(pts) - 1) * 2
            for emitter in vfx.emitters:
                active = emitter.iter_active()
                if not active:
                    continue
                if emitter.mode == "2d":
                    for pt in active:
                        sz = max(1, round(pt.size))
                        half = sz // 2
                        r = Rect(round(pt.x) - half, round(pt.y) - half, sz, sz)
                        self.canvas.draw_rect((pt.color[0], pt.color[1], pt.color[2], pt.alpha), r)
                        draw_calls += 1
                        triangles += 2
                else:
                    draw_calls += len(active)
                    triangles += len(active) * 2

        if lighting_2d is not None and lighting_2d.enabled:
            draw_calls += 1
        if vfx is not None and len(vfx.post_process) > 0:
            draw_calls += len(vfx.post_process)

        # 4. Dynamic text overlays (default z=-1000)
        self.canvas.set_clip(None)
        if text_manager is not None and len(text_manager) > 0:
            text_manager.render(self.canvas, regs)
            draw_calls += len(text_manager)

        # 5. High-priority overlay UI (z < -1000)
        if overlay_ui_items:
            overlay_ui_items.sort(key=lambda entry: (-entry[0], entry[1]))
            for _ui_z, _idx, draw_fn in overlay_ui_items:
                self.canvas.set_clip(None)
                draw_fn(self.canvas)
                draw_calls += 1

        # 6. Present (window-space UI onto `self.window` if test attached one, else logical canvas)
        self.canvas.set_clip(None)
        if self.window is not None:
            win_w, win_h = self.window.get_size()
            if (win_w, win_h) == (self.logical_width, self.logical_height):
                self.window.blit(self.canvas, (0, 0))
            else:
                scaled = self.canvas.scaled((win_w, win_h), smooth=self.smooth_scale)
                self.window.blit(scaled, (0, 0))
            self._draw_window_ui(self.window, (win_w, win_h), ui_manager)
        else:
            self._draw_window_ui(
                self.canvas,
                (self.logical_width, self.logical_height),
                ui_manager,
            )

        self.last_draw_calls = draw_calls
        self.last_triangles = triangles

    # ---- Headless Audio No-ops ----

    def load_sound(self, path: Path) -> SoundHandle | None:
        return None

    def play_sound(
        self,
        handle: SoundHandle,
        volume: float = 1.0,
        pan: float = 0.0,
        pitch: float = 1.0,
        loops: int = 0,
    ) -> bool:
        return False

    def play_music(self, path: Path, loops: int = -1, volume: float = 1.0) -> bool:
        return False

    def stop_music(self) -> None:
        pass

    def set_music_volume(self, volume: float) -> None:
        pass

    def play_music_stems(
        self,
        stems: dict[str, Path],
        loops: int = -1,
        volumes: dict[str, float] | None = None,
    ) -> bool:
        return False

    def set_music_stem_volume(self, name: str, volume: float) -> None:
        pass

    def stop_music_stems(self) -> None:
        pass

    def update_audio(self) -> None:
        pass
