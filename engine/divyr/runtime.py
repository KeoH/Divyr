"""Main Divyr Runtime loop, project manifest (`divyr.toml`) loader, and global 2D/2.5D/3D API helpers."""

from __future__ import annotations

import os
import time
import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable, Iterable

from .audio import AudioManager
from .backends.base import SoundHandle
from .collision import CollisionSystem, set_active_collision_system
from .collision3d import (
    CollisionSystem3D,
    StaticCollider3D,
    set_active_collision_system_3d,
)
from .ipc import DebugIpcServer
from .lighting2d import Light2D, Lighting2D
from .math3d import AABB, Vec3
from .models import GlbMarker, Model, Shader, load_model, load_shader, parse_glb_markers, reload_shaders
from .paths import resolve_resource_path
from .physics import PhysicsWorld2D, PhysicsWorld3D
from .process import Process
from .renderer import InputState, Renderer
from .scene3d import Camera3D, FogConfig, Light3D, Scene3D, Skybox
from .scheduler import Scheduler, set_active_scheduler
from .scroll import Scroll, ScrollManager, Tilemap
from .text import TextManager
from .ui import UIDocument, UIManager
from .vfx import VFXManager

ENGINE_VERSION = "0.13.1"  # x-release-please-version


@dataclass
class Render3DConfig:
    """Optional `[render3d]` section from `divyr.toml`."""

    fov: float = 45.0
    near: float = 0.1
    far: float = 1000.0
    msaa: bool = False
    vsync: bool = True
    ambient_color: tuple[int, int, int] = (90, 95, 110)


@dataclass
class ProjectConfig:
    """Configuration parsed from `divyr.toml` matching `docs/SPEC.md` (v0.5.0)."""

    name: str = "Divyr Game"
    version: str = "0.1.0"
    divyr_version: str = ">=0.1.0"
    resolution: tuple[int, int] = (320, 240)
    fps: int = 60
    entry_point: str = "main.py"
    window_title: str = "Divyr Game"
    scale: int = 2
    mode: str = "2d"  # "2d", "2.5d", "3d"
    backend: str = "auto"  # "auto", "raylib", "headless"
    render3d: Render3DConfig = field(default_factory=Render3DConfig)
    dependencies: list[str] = field(default_factory=list)
    root_dir: Path | None = None


def load_project_config(path: str | Path = "divyr.toml") -> ProjectConfig:
    """Load `divyr.toml` from a project directory or direct file path (supports PyInstaller `_MEIPASS`)."""
    p = resolve_resource_path(path)
    if p.is_dir():
        toml_path = p / "divyr.toml"
    elif p.is_file():
        toml_path = p
    else:
        toml_path = resolve_resource_path(Path(path) / "divyr.toml")
    if not toml_path.is_file():
        raise FileNotFoundError(f"Project manifest not found: {toml_path}")

    with toml_path.open("rb") as fh:
        data = tomllib.load(fh)

    proj = data.get("project", {})
    name = str(proj.get("name", toml_path.parent.name))
    res = proj.get("resolution", [320, 240])
    width = max(1, int(res[0]))
    height = max(1, int(res[1]))
    fps = max(1, int(proj.get("fps", 60)))
    scale = max(1, int(proj.get("scale", 2)))
    window_title = str(proj.get("window_title", name))

    raw_mode = str(proj.get("mode", "2d")).strip().lower()
    mode = raw_mode if raw_mode in ("2d", "2.5d", "3d") else "2d"

    raw_backend = str(proj.get("backend", "auto")).strip().lower()
    backend = raw_backend if raw_backend in ("auto", "raylib", "headless") else "auto"

    r3_raw = data.get("render3d", {}) if isinstance(data.get("render3d"), dict) else {}
    amb_raw = r3_raw.get("ambient_color", [90, 95, 110])
    amb = (
        (int(amb_raw[0]), int(amb_raw[1]), int(amb_raw[2]))
        if isinstance(amb_raw, (list, tuple)) and len(amb_raw) >= 3
        else (90, 95, 110)
    )
    render3d = Render3DConfig(
        fov=float(r3_raw.get("fov", 45.0)),
        near=float(r3_raw.get("near", 0.1)),
        far=float(r3_raw.get("far", 1000.0)),
        msaa=bool(r3_raw.get("msaa", False)),
        vsync=bool(r3_raw.get("vsync", True)),
        ambient_color=amb,
    )

    raw_deps = proj.get("dependencies", [])
    dependencies = (
        [str(dep).strip() for dep in raw_deps if str(dep).strip()]
        if isinstance(raw_deps, list)
        else []
    )

    return ProjectConfig(
        name=name,
        version=str(proj.get("version", "0.1.0")),
        divyr_version=str(proj.get("divyr_version", ">=0.1.0")),
        resolution=(width, height),
        fps=fps,
        entry_point=str(proj.get("entry_point", "main.py")),
        window_title=window_title,
        scale=scale,
        mode=mode,
        backend=backend,
        render3d=render3d,
        dependencies=dependencies,
        root_dir=toml_path.parent.resolve(),
    )


# CLI override context populated by `divyr.cli` when launching a project
_cli_overrides: dict[str, Any] = {}


def set_cli_overrides(**kwargs: Any) -> None:
    _cli_overrides.clear()
    _cli_overrides.update({k: v for k, v in kwargs.items() if v is not None})


def clear_cli_overrides() -> None:
    _cli_overrides.clear()


_active_runtime: Runtime | None = None


def get_runtime() -> Runtime | None:
    return _active_runtime


class Runtime:
    """Orchestrates the fixed-timestep game loop across 2D, 2.5D, and 3D subsystems and IPC."""

    def __init__(
        self,
        width: int = 320,
        height: int = 240,
        fps: int = 60,
        scale: int = 2,
        title: str = "Divyr",
        smooth_scale: bool = False,
        headless: bool = False,
        debug_port: int | None = None,
        clear_color: tuple[int, int, int] = (15, 17, 26),
        collision_cell_size: int = 64,
        mode: str = "2d",
        backend: str = "auto",
        msaa: bool = False,
        vsync: bool = True,
    ) -> None:
        self.width = max(1, int(width))
        self.height = max(1, int(height))
        self.target_fps = max(1, int(fps))
        self.scale = max(1, int(scale))
        self.title = title
        self.mode = mode if mode in ("2d", "2.5d", "3d") else "2d"
        self.headless = bool(headless) or (str(backend).strip().lower() == "headless")
        self.debug_port = debug_port

        self.scheduler = Scheduler()
        self.renderer = Renderer(
            width=self.width,
            height=self.height,
            scale=self.scale,
            title=self.title,
            smooth_scale=smooth_scale,
            headless=self.headless,
            clear_color=clear_color,
            backend_name=backend,
            msaa=msaa,
            vsync=vsync,
        )
        self.collision_system = CollisionSystem(self.renderer, cell_size=collision_cell_size)
        self.collision_system_3d = CollisionSystem3D(cell_size=4.0)
        self.scene_3d = Scene3D()
        self.vfx = VFXManager()
        self.lighting_2d = Lighting2D()
        self.physics_2d = PhysicsWorld2D()
        self.physics_3d = PhysicsWorld3D()
        self.scroll_manager = ScrollManager(self.width, self.height)
        self.audio = AudioManager(enabled=not self.headless, backend=self.renderer.backend)
        self.text_manager = TextManager()
        self.input = InputState()
        self.ui_manager = UIManager(self)
        self.ipc_server: DebugIpcServer | None = None

        self.running: bool = False
        self.paused: bool = False
        self.fps: float = float(self.target_fps)
        self.frame_time_ms: float = 0.0
        self.logic_ms: float = 0.0
        self.render_ms: float = 0.0
        self.ui_ms: float = 0.0
        self.physics_ms: float = 0.0

    @property
    def backend_name(self) -> str:
        return self.renderer.backend_name

    def init(self) -> None:
        self.renderer.init()
        self.audio.attach_backend(self.renderer.backend)
        if not self.headless:
            self.audio.init()

        if self.debug_port is not None and self.ipc_server is None:
            self.ipc_server = DebugIpcServer(
                runtime=self,
                port=self.debug_port,
                engine_version=ENGINE_VERSION,
            )
            self.ipc_server.start()

    def _pump_events(self) -> None:
        self.renderer.backend.poll_input(self.input, (self.width, self.height))
        if self.input.quit_requested:
            self.running = False

    def _cleanup_dead_ui_owners(self) -> None:
        """Unload any UI documents owned by processes that are no longer alive."""
        docs_obj = getattr(self.ui_manager, "documents", None)
        if docs_obj is None:
            docs_obj = getattr(self.ui_manager, "_documents", None)
        if docs_obj is None:
            return
        docs = list(docs_obj.values()) if isinstance(docs_obj, dict) else list(docs_obj)
        dead_pids: set[int] = set()
        for doc in docs:
            owner_pid = getattr(doc, "owner_pid", None)
            if owner_pid is not None and self.scheduler.get(owner_pid) is None:
                dead_pids.add(int(owner_pid))
        for pid in dead_pids:
            self.ui_manager.unload_for_process(pid)

    def step_once(self) -> None:
        """Execute a single logical frame (input, UI, scheduler, 3D scene/collision, scroll, render)."""
        frame_start = time.perf_counter()
        dt = max(1e-4, 1.0 / float(self.target_fps))

        self._pump_events()
        self.audio.update(dt)

        ui_input_start = time.perf_counter()
        self.ui_manager.process_input(self.input)
        if hasattr(self.ui_manager, "wants_text_input"):
            self.renderer.set_text_input_enabled(bool(self.ui_manager.wants_text_input()))
        ui_input_end = time.perf_counter()

        logic_start = time.perf_counter()
        in_hit_stop = self.vfx.consume_hit_stop()
        if not in_hit_stop:
            self.collision_system.invalidate()
            self.collision_system_3d.invalidate()
            self.scheduler.step()
            self._cleanup_dead_ui_owners()

        ui_sync_start = time.perf_counter()
        self.ui_manager.sync_bindings(dt)
        ui_sync_end = time.perf_counter()

        phys_start = time.perf_counter()
        if not in_hit_stop:
            self.physics_2d.step(dt, scheduler=self.scheduler)
            self.physics_3d.step(dt, scheduler=self.scheduler)
        self.vfx.update(dt)
        self.scene_3d.update()
        self.scroll_manager.update()
        phys_end = time.perf_counter()
        logic_end = phys_end

        render_start = time.perf_counter()
        renderable = list(self.scheduler.iter_renderable())
        self.renderer.render_frame(
            processes=renderable,
            scroll_manager=self.scroll_manager,
            text_manager=self.text_manager,
            ui_manager=self.ui_manager,
            scene_3d=self.scene_3d,
            collision_3d=self.collision_system_3d,
            vfx=self.vfx,
            lighting_2d=self.lighting_2d,
        )
        render_end = time.perf_counter()

        self.logic_ms = (logic_end - logic_start) * 1000.0
        self.physics_ms = (phys_end - phys_start) * 1000.0
        self.render_ms = (render_end - render_start) * 1000.0
        ui_manager_ms = float(getattr(self.ui_manager, "last_ui_ms", 0.0))
        ui_step_ms = ((ui_input_end - ui_input_start) + (ui_sync_end - ui_sync_start)) * 1000.0
        self.ui_ms = ui_manager_ms if ui_manager_ms > 0.0 else ui_step_ms
        self.frame_time_ms = (render_end - frame_start) * 1000.0

    def run(
        self,
        setup: Callable[[], Any] | type[Process] | Process | None = None,
        *,
        max_frames: int | None = None,
    ) -> None:
        """Start the fixed-timestep game loop."""
        global _active_runtime
        prev_runtime = _active_runtime
        prev_sched = set_active_scheduler(self.scheduler)
        prev_coll = set_active_collision_system(self.collision_system)
        prev_coll_3d = set_active_collision_system_3d(self.collision_system_3d)
        _active_runtime = self

        try:
            self.init()

            if setup is not None:
                if isinstance(setup, Process):
                    self.scheduler.spawn(setup)
                elif isinstance(setup, type) and issubclass(setup, Process):
                    proc = setup()
                    self.scheduler.spawn(proc)
                elif callable(setup):
                    res = setup()
                    if isinstance(res, Process):
                        self.scheduler.spawn(res)

            self.running = True
            target_dt = 1.0 / float(self.target_fps)
            last_time = time.perf_counter()
            accumulator = 0.0
            fps_window_start = last_time
            fps_frames = 0
            frames_executed = 0

            while self.running:
                if self.ipc_server is not None:
                    self.ipc_server.poll(timeout=0.0)

                if self.paused:
                    self._pump_events()
                    time.sleep(0.005)
                    last_time = time.perf_counter()
                    continue

                if self.headless and max_frames is not None:
                    self.step_once()
                    frames_executed += 1
                    self.fps = float(self.target_fps)
                    if frames_executed >= max_frames:
                        break
                    continue

                now = time.perf_counter()
                elapsed = min(now - last_time, 0.25)
                last_time = now
                accumulator += elapsed

                stepped = False
                while accumulator >= target_dt and self.running and not self.paused:
                    self.step_once()
                    accumulator -= target_dt
                    stepped = True
                    fps_frames += 1
                    frames_executed += 1
                    if self.ipc_server is not None:
                        self.ipc_server.poll(timeout=0.0)
                    if max_frames is not None and frames_executed >= max_frames:
                        self.running = False
                        break

                now_after = time.perf_counter()
                if now_after - fps_window_start >= 0.5:
                    dt_win = now_after - fps_window_start
                    self.fps = fps_frames / dt_win if dt_win > 0 else float(self.target_fps)
                    fps_window_start = now_after
                    fps_frames = 0

                if not stepped:
                    sleep_time = max(0.001, target_dt - accumulator)
                    time.sleep(min(sleep_time, 0.01))
        finally:
            self.running = False
            if self.ipc_server is not None:
                self.ipc_server.stop()
                self.ipc_server = None
            self.renderer.shutdown()
            _active_runtime = prev_runtime
            set_active_scheduler(prev_sched)
            set_active_collision_system(prev_coll)
            set_active_collision_system_3d(prev_coll_3d)


def run(
    setup: Callable[[], Any] | type[Process] | Process | None = None,
    *,
    width: int | None = None,
    height: int | None = None,
    fps: int | None = None,
    scale: int | None = None,
    title: str | None = None,
    smooth_scale: bool = False,
    headless: bool | None = None,
    debug_port: int | None = None,
    max_frames: int | None = None,
    clear_color: tuple[int, int, int] = (15, 17, 26),
    mode: str | None = None,
    backend: str | None = None,
) -> Runtime:
    """High-level entry point to launch a Divyr 2D/2.5D/3D game."""
    cfg: ProjectConfig | None = None
    if not _cli_overrides and any(
        v is None for v in (width, height, fps, scale, title, mode, backend)
    ):
        manifest = resolve_resource_path("divyr.toml")
        if manifest.is_file():
            try:
                cfg = load_project_config(manifest)
            except Exception:
                cfg = None

    eff_width = _cli_overrides.get(
        "width", width if width is not None else (cfg.resolution[0] if cfg else 320)
    )
    eff_height = _cli_overrides.get(
        "height", height if height is not None else (cfg.resolution[1] if cfg else 240)
    )
    eff_fps = _cli_overrides.get(
        "fps", fps if fps is not None else (cfg.fps if cfg else 60)
    )
    eff_scale = _cli_overrides.get(
        "scale", scale if scale is not None else (cfg.scale if cfg else 2)
    )
    eff_title = _cli_overrides.get(
        "title", title if title is not None else (cfg.window_title if cfg else "Divyr")
    )
    eff_mode = _cli_overrides.get(
        "mode", mode if mode is not None else (cfg.mode if cfg else "2d")
    )
    eff_backend = _cli_overrides.get(
        "backend", backend if backend is not None else (cfg.backend if cfg else "auto")
    )
    eff_headless = _cli_overrides.get("headless", headless if headless is not None else False)
    eff_max_frames = _cli_overrides.get("max_frames", max_frames)
    eff_msaa = bool(_cli_overrides.get("msaa", cfg.render3d.msaa if cfg else False))
    eff_vsync = bool(_cli_overrides.get("vsync", cfg.render3d.vsync if cfg else True))

    eff_debug_port = _cli_overrides.get("debug_port", debug_port)
    if eff_debug_port is None:
        env_port = os.environ.get("DIVYR_DEBUG_PORT")
        if env_port:
            try:
                eff_debug_port = int(env_port)
            except ValueError:
                pass

    runtime = Runtime(
        width=eff_width,
        height=eff_height,
        fps=eff_fps,
        scale=eff_scale,
        title=eff_title,
        smooth_scale=smooth_scale,
        headless=eff_headless,
        debug_port=eff_debug_port,
        clear_color=clear_color,
        mode=eff_mode,
        backend=eff_backend,
        msaa=eff_msaa,
        vsync=eff_vsync,
    )
    if cfg is not None:
        runtime.scene_3d.ambient_color = cfg.render3d.ambient_color
    runtime.run(setup=setup, max_frames=eff_max_frames)
    return runtime


# ---- Global DIV-style convenience wrappers (2D + 2.5D + 3D) ----

def key(name_or_code: str | int, *, ignore_ui: bool = False) -> bool:
    rt = get_runtime()
    return rt.input.key(name_or_code, ignore_ui=ignore_ui) if rt is not None else False


def key_pressed(name_or_code: str | int, *, ignore_ui: bool = False) -> bool:
    rt = get_runtime()
    return rt.input.key_pressed(name_or_code, ignore_ui=ignore_ui) if rt is not None else False


def key_released(name_or_code: str | int, *, ignore_ui: bool = False) -> bool:
    rt = get_runtime()
    return rt.input.key_released(name_or_code, ignore_ui=ignore_ui) if rt is not None else False


def mouse_pos() -> tuple[float, float]:
    rt = get_runtime()
    return (rt.input.mouse_x, rt.input.mouse_y) if rt is not None else (0.0, 0.0)


def mouse_delta() -> tuple[float, float]:
    rt = get_runtime()
    return (rt.input.mouse_dx, rt.input.mouse_dy) if rt is not None else (0.0, 0.0)


def lock_cursor(locked: bool = True) -> None:
    rt = get_runtime()
    if rt is not None:
        rt.renderer.set_cursor_locked(bool(locked))


def mouse_buttons(*, ignore_ui: bool = False) -> tuple[bool, bool, bool]:
    rt = get_runtime()
    if rt is None:
        return (False, False, False)
    if rt.input.pointer_consumed and not ignore_ui:
        return (False, False, False)
    return rt.input.mouse_buttons


def mouse_pressed(*, ignore_ui: bool = False) -> tuple[bool, bool, bool]:
    rt = get_runtime()
    if rt is None:
        return (False, False, False)
    if rt.input.pointer_consumed and not ignore_ui:
        return (False, False, False)
    return rt.input.mouse_pressed


def gamepad_axis(axis: int, joy_index: int = 0) -> float:
    rt = get_runtime()
    return rt.input.gamepad_axis(axis, joy_index) if rt is not None else 0.0


def gamepad_button(button: int, joy_index: int = 0) -> bool:
    rt = get_runtime()
    return rt.input.gamepad_button(button, joy_index) if rt is not None else False


def define_region(region_id: int, x: int, y: int, width: int, height: int) -> None:
    rt = get_runtime()
    if rt is not None:
        rt.renderer.define_region(region_id, x, y, width, height)


def set_clear_color(r: int, g: int, b: int) -> None:
    rt = get_runtime()
    if rt is not None:
        rt.renderer.clear_color = (int(r), int(g), int(b))


def start_scroll(
    scroll_id: int = 0,
    *,
    region: int = 0,
    width: int | None = None,
    height: int | None = None,
    tilemap: Tilemap | None = None,
    target: Process | None = None,
    smoothing: float = 1.0,
) -> Scroll | None:
    rt = get_runtime()
    if rt is None:
        return None
    return rt.scroll_manager.start_scroll(
        scroll_id=scroll_id,
        region=region,
        width=width,
        height=height,
        tilemap=tilemap,
        target=target,
        smoothing=smoothing,
    )


def stop_scroll(scroll_id: int = 0) -> None:
    rt = get_runtime()
    if rt is not None:
        rt.scroll_manager.stop_scroll(scroll_id)


def get_scroll(scroll_id: int = 0) -> Scroll | None:
    rt = get_runtime()
    return rt.scroll_manager.get(scroll_id) if rt is not None else None


def write(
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
    rt = get_runtime()
    if rt is None:
        return 0
    return rt.text_manager.write(
        x,
        y,
        text,
        color=color,
        align=align,
        valign=valign,
        size=size,
        font=font,
        region=region,
        z=z,
        antialias=antialias,
    )


def update_text(text_id: int, text: str | Callable[[], str]) -> bool:
    rt = get_runtime()
    return rt.text_manager.update_text(text_id, text) if rt is not None else False


def delete_text(text_id: int) -> bool:
    rt = get_runtime()
    return rt.text_manager.delete_text(text_id) if rt is not None else False


def delete_all_texts() -> None:
    rt = get_runtime()
    if rt is not None:
        rt.text_manager.delete_all_texts()


def load_sound(path: str | Path) -> SoundHandle | None:
    rt = get_runtime()
    return rt.audio.load_sound(path) if rt is not None else None


def play_sound(
    sound_or_path: SoundHandle | str | Path | None,
    volume: float = 1.0,
    pan: float = 0.0,
    loops: int = 0,
    *,
    pitch: float = 1.0,
    position_3d: Vec3 | Iterable[float] | None = None,
    max_distance: float = 30.0,
) -> SoundHandle | None:
    rt = get_runtime()
    if rt is None:
        return None
    listener_pos = None
    listener_right = None
    if position_3d is not None and rt.scene_3d.active_camera is not None:
        cam = rt.scene_3d.active_camera
        listener_pos = cam.position
        fwd = (cam.target - cam.position).normalized()
        listener_right = fwd.cross(cam.up).normalized()
    return rt.audio.play_sound(
        sound_or_path,
        volume=volume,
        pan=pan,
        loops=loops,
        pitch=pitch,
        position_3d=position_3d,
        listener_pos=listener_pos,
        listener_right=listener_right,
        max_distance=max_distance,
    )


def play_music(path: str | Path, loops: int = -1, volume: float = 1.0) -> bool:
    rt = get_runtime()
    return rt.audio.play_music(path, loops=loops, volume=volume) if rt is not None else False


def stop_music() -> None:
    rt = get_runtime()
    if rt is not None:
        rt.audio.stop_music()


def play_music_stems(
    stems: dict[str, str | Path],
    *,
    volumes: dict[str, float] | None = None,
    loops: int = -1,
) -> bool:
    """Start synchronized multi-stem adaptive music (e.g. base, combat, vocals)."""
    rt = get_runtime()
    return rt.audio.play_music_stems(stems, volumes=volumes, loops=loops) if rt is not None else False


def set_stem_volume(name: str, volume: float, *, fade_seconds: float = 0.0) -> bool:
    """Set or smoothly crossfade the volume of a single adaptive music stem."""
    rt = get_runtime()
    return rt.audio.set_stem_volume(name, volume, fade_seconds=fade_seconds) if rt is not None else False


def set_music_mix(mix: dict[str, float], *, fade_seconds: float = 0.5) -> None:
    """Crossfade multiple adaptive music stems simultaneously."""
    rt = get_runtime()
    if rt is not None:
        rt.audio.set_music_mix(mix, fade_seconds=fade_seconds)


def get_stem_volume(name: str) -> float:
    rt = get_runtime()
    return rt.audio.get_stem_volume(name) if rt is not None else 0.0


def stop_music_stems() -> None:
    rt = get_runtime()
    if rt is not None:
        rt.audio.stop_music_stems()


def add_telegraph(
    shape: str = "circle",
    x: float = 0.0,
    y: float = 0.0,
    z: float = 0.0,
    *,
    mode: str = "2d",
    radius: float = 48.0,
    length: float = 120.0,
    width: float = 24.0,
    angle: float = 0.0,
    arc_deg: float = 60.0,
    duration: float = 0.8,
    progress: float = 0.0,
    color: tuple[int, int, int] = (255, 65, 65),
    fill_alpha: int = 75,
    border_alpha: int = 215,
    z_order: int = 10,
) -> Any:
    """Register a ground-projected attack warning decal (`circle`, `cone`, `line`, `rect`)."""
    from .vfx import TelegraphDecal

    rt = get_runtime()
    decal = TelegraphDecal(
        shape=shape,
        x=x,
        y=y,
        z=z,
        mode=mode,
        radius=radius,
        length=length,
        width=width,
        angle=angle,
        arc_deg=arc_deg,
        duration=duration,
        progress=progress,
        color=color,
        fill_alpha=fill_alpha,
        border_alpha=border_alpha,
        z_order=z_order,
    )
    if rt is not None:
        rt.vfx.register_telegraph(decal)
    return decal


def spawn_afterimage(
    proc: Any,
    *,
    lifetime: float = 0.22,
    color: tuple[int, int, int] = (140, 200, 255),
    alpha: int = 160,
) -> Any:
    """Capture a fading sprite ghost from a `Process` or `Process3D`."""
    rt = get_runtime()
    if rt is None:
        return None
    return rt.vfx.spawn_afterimage(proc, lifetime=lifetime, color=color, alpha=alpha)


def load_ui(
    path: str | Path,
    z: int = -500,
    visible: bool = True,
    coordinate_space: str = "logical",
    *,
    owner_pid: int | None = None,
) -> UIDocument | None:
    """Load and mount a declarative `.dui` document onto the active Runtime's UIManager."""
    rt = get_runtime()
    if rt is None:
        return None
    return rt.ui_manager.load(
        str(path),
        z=int(z),
        owner_pid=owner_pid,
        visible=bool(visible),
        coordinate_space=coordinate_space,
    )


def unload_ui(doc_or_id: UIDocument | str) -> bool:
    rt = get_runtime()
    if rt is None:
        return False
    return rt.ui_manager.unload(doc_or_id)


def ui_wants_mouse() -> bool:
    rt = get_runtime()
    return bool(rt.ui_manager.wants_mouse()) if rt is not None else False


def ui_wants_keyboard() -> bool:
    rt = get_runtime()
    return bool(rt.ui_manager.wants_keyboard()) if rt is not None else False


# ---- 3D / 2.5D Scene & Asset Helpers ----

def set_camera_3d(camera: Camera3D | None) -> Camera3D | None:
    rt = get_runtime()
    return rt.scene_3d.set_camera(camera) if rt is not None else camera


def get_camera_3d() -> Camera3D | None:
    rt = get_runtime()
    return rt.scene_3d.active_camera if rt is not None else None


def add_light(light: Light3D) -> Light3D:
    rt = get_runtime()
    if rt is not None:
        rt.scene_3d.add_light(light)
    return light


def clear_lights() -> None:
    rt = get_runtime()
    if rt is not None:
        rt.scene_3d.clear_lights()


def set_fog(fog: FogConfig | None) -> FogConfig | None:
    rt = get_runtime()
    return rt.scene_3d.set_fog(fog) if rt is not None else fog


def set_skybox(skybox: Skybox | None) -> Skybox | None:
    rt = get_runtime()
    if rt is not None:
        rt.scene_3d.skybox = skybox
    return skybox


def set_debug_draw_3d(
    *,
    wireframe: bool | None = None,
    colliders: bool | None = None,
    grid: bool | None = None,
    axes: bool | None = None,
    raycasts: bool | None = None,
) -> dict[str, bool]:
    rt = get_runtime()
    if rt is None:
        return {}
    rt.scene_3d.debug_draw.update(
        wireframe=wireframe,
        colliders=colliders,
        grid=grid,
        axes=axes,
        raycasts=raycasts,
    )
    return rt.scene_3d.debug_draw.to_ipc_dict()


def add_static_collider(
    aabb: AABB,
    name: str = "collider",
    *,
    layer: int = 1,
    tag: str = "world",
) -> StaticCollider3D | None:
    rt = get_runtime()
    if rt is None:
        return None
    return rt.collision_system_3d.add_static_collider(aabb, name=name, layer=layer, tag=tag)


def clear_static_colliders() -> None:
    rt = get_runtime()
    if rt is not None:
        rt.collision_system_3d.clear_static()


def spawn_from_glb(
    path: str | Path,
    mapping: dict[str, Callable[[GlbMarker], Any]] | None = None,
    *,
    create_colliders: bool = True,
    collider_prefixes: tuple[str, ...] = ("collider_", "colision_"),
) -> list[Any]:
    """Parse named markers from a `.glb`/`.gltf` level, register static colliders, and spawn processes.

    For each node in `path`:
    - If `create_colliders` is True and `node.name` starts with any prefix in `collider_prefixes`,
      registers a `StaticCollider3D` from `marker.mesh_bounds` (or a box of size `marker.scale`
      centered at `marker.position`) onto the active runtime's `CollisionSystem3D`.
    - If `mapping` is provided, matches exact name first, then longest matching prefix key,
      and calls `factory(marker)`.
    """
    markers = parse_glb_markers(path)
    rt = get_runtime()
    spawned: list[Any] = []
    map_items = list(mapping.items()) if mapping else []

    for m in markers:
        lname = m.name.lower()
        if create_colliders and rt is not None and any(lname.startswith(p) for p in collider_prefixes):
            aabb = (
                m.mesh_bounds
                if m.mesh_bounds is not None
                else AABB.from_center_size(m.position, m.scale)
            )
            rt.collision_system_3d.add_static_collider(aabb, name=m.name, tag="glb")

        if map_items:
            factory: Callable[[GlbMarker], Any] | None = None
            if mapping and m.name in mapping:
                factory = mapping[m.name]
            else:
                best_len = -1
                for prefix, fn in map_items:
                    if m.name.startswith(prefix) and len(prefix) > best_len:
                        best_len = len(prefix)
                        factory = fn
            if factory is not None:
                obj = factory(m)
                if obj is not None:
                    spawned.append(obj)

    return spawned


def exit_game() -> None:
    """Request clean shutdown of the active Runtime loop."""
    rt = get_runtime()
    if rt is not None:
        rt.running = False


# ---- VFX, Post-Processing, 2D Lighting & Physics Global Helpers ----

def add_effect(name: str, **params: Any) -> Any:
    rt = get_runtime()
    return rt.vfx.post_process.add(name, **params) if rt is not None else None


def remove_effect(name: str) -> bool:
    rt = get_runtime()
    return rt.vfx.post_process.remove(name) if rt is not None else False


def clear_effects() -> None:
    rt = get_runtime()
    if rt is not None:
        rt.vfx.post_process.clear()


def get_effects() -> list[str]:
    rt = get_runtime()
    return rt.vfx.post_process.names() if rt is not None else []


def hit_stop(frames: int) -> None:
    """Freeze gameplay logic and physics for `frames` frames while keeping render/shake/UI active."""
    rt = get_runtime()
    if rt is not None:
        rt.vfx.hit_stop(frames)


def camera_shake(intensity: float, duration_frames: int, decay: float = 0.9) -> None:
    """Trigger decaying camera shake on active 3D camera, active 2D scrolls, and global VFX shake."""
    rt = get_runtime()
    if rt is None:
        return
    rt.vfx.trigger_shake(intensity, duration_frames, decay=decay)
    if rt.scene_3d.active_camera is not None:
        rt.scene_3d.active_camera.shake(intensity, duration_frames, decay=decay)
    for sc in rt.scroll_manager.iter_scrolls():
        sc.camera.shake(intensity, duration_frames, decay=decay)


def add_light_2d(
    x: float,
    y: float,
    radius: float = 120.0,
    color: tuple[int, int, int] = (255, 255, 200),
    intensity: float = 1.0,
    *,
    name: str | None = None,
) -> Light2D | None:
    rt = get_runtime()
    if rt is None:
        return None
    return rt.lighting_2d.add_light(x, y, radius=radius, color=color, intensity=intensity, name=name)


def clear_lights_2d() -> None:
    rt = get_runtime()
    if rt is not None:
        rt.lighting_2d.clear()


def set_ambient_2d(color: tuple[int, int, int] = (40, 40, 60)) -> None:
    rt = get_runtime()
    if rt is not None:
        rt.lighting_2d.set_ambient(color)


def set_physics_gravity_2d(gx: float, gy: float) -> None:
    rt = get_runtime()
    if rt is not None:
        rt.physics_2d.gravity = (float(gx), float(gy))


def set_physics_gravity_3d(gx: float, gy: float, gz: float) -> None:
    rt = get_runtime()
    if rt is not None:
        rt.physics_3d.gravity = (float(gx), float(gy), float(gz))
