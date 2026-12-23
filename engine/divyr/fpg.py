"""Modern FPG (`.dfpg` directory with `atlas.json` + PNGs) loader and registry.

Backed by CPU-side RGBA `Surface` (Pillow) + lazy bit-packed `AlphaMask` + lazy GPU texture handle
so `.dfpg` loading works seamlessly without an active OpenGL context (tests & headless runs).
"""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable

from PIL import Image

from .backends.base import AlphaMask, Rect, Surface
from .paths import resolve_resource_path


@dataclass(slots=True)
class AnimationClip:
    """Named sequence of FPG graph IDs/aliases with frame-rate, looping, and per-frame events."""

    name: str
    frames: list[int | str]
    fps: float = 12.0
    loop: bool = True
    events: dict[int, str] = field(default_factory=dict)

    def __post_init__(self) -> None:
        self.name = str(self.name)
        self.frames = list(self.frames)
        self.fps = max(0.1, float(self.fps))
        self.loop = bool(self.loop)
        normalized: dict[int, str] = {}
        for k, v in (self.events or {}).items():
            normalized[int(k)] = str(v)
        self.events = normalized


class AnimationController:
    """Stateful playback controller for `AnimationClip`s with frame-accurate event triggers."""

    def __init__(
        self,
        fpg: Fpg | None = None,
        *,
        on_event: Callable[[str], Any] | None = None,
    ) -> None:
        self.fpg: Fpg | None = fpg
        self.on_event: Callable[[str], Any] | None = on_event
        self.current_clip: AnimationClip | None = None
        self.frame_index: int = 0
        self.speed: float = 1.0
        self.playing: bool = False
        self.finished: bool = False
        self._accum: float = 0.0
        self._entered_frame_event_fired: bool = False

    @property
    def current_graph(self) -> int | str | None:
        if self.current_clip is None or not self.current_clip.frames:
            return None
        idx = max(0, min(len(self.current_clip.frames) - 1, self.frame_index))
        return self.current_clip.frames[idx]

    def play(
        self,
        clip_or_name: AnimationClip | str,
        *,
        restart: bool = False,
        speed: float = 1.0,
    ) -> list[str]:
        """Start (or continue) playing a clip. Returns any frame-0 events immediately fired."""
        clip: AnimationClip | None
        if isinstance(clip_or_name, AnimationClip):
            clip = clip_or_name
        else:
            clip = self.fpg.get_animation(str(clip_or_name)) if self.fpg is not None else None
        if clip is None or not clip.frames:
            return []

        self.speed = max(0.0, float(speed))
        if self.current_clip is clip and not restart and self.playing:
            return []

        self.current_clip = clip
        self.frame_index = 0
        self._accum = 0.0
        self.playing = True
        self.finished = False
        self._entered_frame_event_fired = True

        fired: list[str] = []
        ev = clip.events.get(0)
        if ev is not None:
            fired.append(ev)
            if self.on_event is not None:
                self.on_event(ev)
        return fired

    def stop(self) -> None:
        self.playing = False

    def update(self, dt: float) -> list[str]:
        """Advance animation by `dt` seconds and return all frame event names triggered on this step."""
        clip = self.current_clip
        if clip is None or not self.playing or not clip.frames:
            return []

        fired: list[str] = []
        if not self._entered_frame_event_fired:
            self._entered_frame_event_fired = True
            ev0 = clip.events.get(self.frame_index)
            if ev0 is not None:
                fired.append(ev0)
                if self.on_event is not None:
                    self.on_event(ev0)

        frame_dur = 1.0 / max(0.1, clip.fps)
        self._accum += max(0.0, float(dt)) * self.speed
        n = len(clip.frames)

        while self._accum >= frame_dur and self.playing:
            self._accum -= frame_dur
            next_idx = self.frame_index + 1
            if next_idx >= n:
                if clip.loop:
                    self.frame_index = 0
                else:
                    self.frame_index = n - 1
                    self.playing = False
                    self.finished = True
                    break
            else:
                self.frame_index = next_idx

            ev = clip.events.get(self.frame_index)
            if ev is not None:
                fired.append(ev)
                if self.on_event is not None:
                    self.on_event(ev)

        return fired


def _parse_nine_slice(raw: Any) -> list[int] | None:
    """Normalize optional `nine_slice` metadata to `[top, right, bottom, left]` ints."""
    if raw is None:
        return None
    if isinstance(raw, (int, float)) and not isinstance(raw, bool):
        v = max(0, int(raw))
        return [v, v, v, v]
    if isinstance(raw, (list, tuple)):
        vals = [max(0, int(x)) for x in raw]
        if len(vals) == 1:
            return [vals[0], vals[0], vals[0], vals[0]]
        if len(vals) == 2:
            return [vals[0], vals[1], vals[0], vals[1]]
        if len(vals) == 4:
            return vals
    return None


@dataclass
class SpriteEntry:
    """Single graphic inside an FPG library."""

    id: int
    surface: Surface
    alias: str | None = None
    control_points: dict[int, tuple[float, float]] = field(default_factory=dict)
    nine_slice: list[int] | None = None
    normal_map: Surface | None = None
    _alpha_mask: AlphaMask | None = field(default=None, repr=False, compare=False)
    _gpu_texture: Any = field(default=None, repr=False, compare=False)
    _gpu_backend_id: int = field(default=0, repr=False, compare=False)

    @property
    def width(self) -> int:
        return self.surface.width

    @property
    def height(self) -> int:
        return self.surface.height

    @property
    def image(self) -> Image.Image:
        return self.surface.image

    def get_alpha_mask(self) -> AlphaMask:
        if self._alpha_mask is None:
            self._alpha_mask = AlphaMask.from_surface(self.surface)
        return self._alpha_mask

    def get_control_point(self, point_id: int) -> tuple[float, float]:
        """Return `(x, y)` in local sprite pixel coords.

        Point 0 defaults to `(width // 2, height // 2)` per `docs/SPEC.md`.
        Unknown points fall back to point 0.
        """
        if point_id in self.control_points:
            return self.control_points[point_id]
        if point_id == 0:
            return (float(self.width // 2), float(self.height // 2))
        return self.get_control_point(0)


class Fpg:
    """Collection of sprites indexed by positive integer ID and optional string alias."""

    def __init__(self, fpg_id: int, name: str = "", path: Path | None = None) -> None:
        self.id: int = int(fpg_id)
        self.name: str = name
        self.path: Path | None = path
        self._by_id: dict[int, SpriteEntry] = {}
        self._by_alias: dict[str, SpriteEntry] = {}
        self._animations: dict[str, AnimationClip] = {}

    def add_animation(
        self,
        name: str,
        frames: list[int | str],
        *,
        fps: float = 12.0,
        loop: bool = True,
        events: dict[int, str] | None = None,
    ) -> AnimationClip:
        """Define or replace a named `AnimationClip` in this FPG."""
        clip = AnimationClip(
            name=name,
            frames=frames,
            fps=fps,
            loop=loop,
            events=events or {},
        )
        self._animations[clip.name] = clip
        return clip

    def get_animation(self, name: str) -> AnimationClip | None:
        return self._animations.get(str(name))

    @property
    def animations(self) -> dict[str, AnimationClip]:
        return dict(self._animations)

    def add_sprite(self, entry: SpriteEntry) -> None:
        if entry.id < 1:
            raise ValueError(f"Graph id must be >= 1, got {entry.id}")
        self._by_id[entry.id] = entry
        if entry.alias:
            self._by_alias[entry.alias] = entry

    def add_surface(
        self,
        graph_id: int,
        surface: Surface | Image.Image,
        alias: str | None = None,
        control_points: dict[int, tuple[float, float]] | list[dict[str, Any]] | None = None,
        nine_slice: list[int] | tuple[int, int, int, int] | int | None = None,
        normal_map: Surface | Image.Image | None = None,
    ) -> SpriteEntry:
        """Programmatically add a `Surface` or `PIL.Image` to this FPG."""
        cp_map: dict[int, tuple[float, float]] = {}
        if isinstance(control_points, dict):
            for k, v in control_points.items():
                cp_map[int(k)] = (float(v[0]), float(v[1]))
        elif isinstance(control_points, list):
            for item in control_points:
                cp_map[int(item["id"])] = (float(item["x"]), float(item["y"]))

        surf_obj = surface if isinstance(surface, Surface) else Surface(surface)
        norm_obj = (
            normal_map
            if (normal_map is None or isinstance(normal_map, Surface))
            else Surface(normal_map)
        )
        entry = SpriteEntry(
            id=int(graph_id),
            surface=surf_obj,
            alias=alias,
            control_points=cp_map,
            nine_slice=_parse_nine_slice(nine_slice),
            normal_map=norm_obj,
        )
        self.add_sprite(entry)
        return entry

    def get(self, key: int | str) -> SpriteEntry | None:
        """Look up a sprite by numeric ID or string alias."""
        if isinstance(key, int):
            return self._by_id.get(key)
        if isinstance(key, str):
            return self._by_alias.get(key)
        return None

    def surface(self, key: int | str) -> Surface | None:
        entry = self.get(key)
        return entry.surface if entry is not None else None

    def __getitem__(self, key: int | str) -> SpriteEntry:
        entry = self.get(key)
        if entry is None:
            raise KeyError(f"Graph {key!r} not found in FPG {self.name!r}")
        return entry

    def __contains__(self, key: int | str) -> bool:
        return self.get(key) is not None

    def __len__(self) -> int:
        return len(self._by_id)

    @property
    def ids(self) -> list[int]:
        return sorted(self._by_id.keys())

    @property
    def aliases(self) -> dict[str, int]:
        return {alias: entry.id for alias, entry in self._by_alias.items()}


# Global FPG registry
_fpg_registry: dict[int, Fpg] = {}
_next_fpg_id: int = 1
_default_fpg_id: int | None = None


def reset_fpg_registry() -> None:
    """Clear all loaded FPGs (useful between tests or runs)."""
    global _next_fpg_id, _default_fpg_id
    _fpg_registry.clear()
    _next_fpg_id = 1
    _default_fpg_id = None


def register_fpg(fpg: Fpg) -> Fpg:
    """Register an Fpg instance in the global registry."""
    global _default_fpg_id
    _fpg_registry[fpg.id] = fpg
    if _default_fpg_id is None:
        _default_fpg_id = fpg.id
    return fpg


def create_fpg(name: str = "procedural") -> Fpg:
    """Create and register a new empty in-memory FPG."""
    global _next_fpg_id
    fpg = Fpg(fpg_id=_next_fpg_id, name=name)
    _next_fpg_id += 1
    return register_fpg(fpg)


def resolve_fpg(fpg_ref: Fpg | int | str | Path | None) -> Fpg | None:
    """Resolve an Fpg object, integer ID, name/stem/filename/path string, or None (default FPG)."""
    if isinstance(fpg_ref, Fpg):
        return fpg_ref
    if isinstance(fpg_ref, int) and not isinstance(fpg_ref, bool):
        return _fpg_registry.get(fpg_ref)
    if fpg_ref is None:
        if _default_fpg_id is not None:
            return _fpg_registry.get(_default_fpg_id)
        return None

    if isinstance(fpg_ref, (str, Path)):
        raw = str(fpg_ref).strip()
        if not raw:
            return None
        ref_path = Path(raw)
        ref_name = ref_path.name
        ref_stem = ref_path.stem
        ref_lower = raw.lower()
        ref_name_lower = ref_name.lower()
        ref_stem_lower = ref_stem.lower()

        # 1. Exact match on fpg.name
        for fpg in _fpg_registry.values():
            if fpg.name == raw:
                return fpg

        # 2. Match on fpg.path (full path, filename, or stem)
        resolved_cand: Path | None = None
        try:
            cand = resolve_resource_path(raw)
            if cand.exists():
                resolved_cand = cand.resolve()
        except OSError:
            resolved_cand = None

        for fpg in _fpg_registry.values():
            if fpg.path is not None:
                if str(fpg.path) == raw or fpg.path.name == ref_name or fpg.path.stem == ref_stem:
                    return fpg
                if resolved_cand is not None:
                    try:
                        if fpg.path.resolve() == resolved_cand:
                            return fpg
                    except OSError:
                        pass

        # 3. Case-insensitive fallback on name, filename, or stem
        for fpg in _fpg_registry.values():
            if fpg.name.lower() in (ref_lower, ref_stem_lower):
                return fpg
            if fpg.path is not None and (
                fpg.path.name.lower() == ref_name_lower or fpg.path.stem.lower() == ref_stem_lower
            ):
                return fpg

        # 4. Numeric string ID fallback
        if raw.isdigit():
            return _fpg_registry.get(int(raw))

    return None


def _load_image_surface(image_path: Path) -> Surface:
    return Surface.from_file(image_path)


def load_fpg(path: str | Path) -> Fpg:
    """Load a modern `.dfpg` directory (containing `atlas.json` + PNGs) into an `Fpg`."""
    global _next_fpg_id

    fpg_path = resolve_resource_path(path)
    if fpg_path.is_file() and fpg_path.name == "atlas.json":
        atlas_file = fpg_path
        fpg_dir = fpg_path.parent
    else:
        fpg_dir = fpg_path
        atlas_file = fpg_dir / "atlas.json"

    if not atlas_file.is_file():
        raise FileNotFoundError(f"FPG manifest not found: {atlas_file}")

    with atlas_file.open("r", encoding="utf-8") as fh:
        data = json.load(fh)

    fpg_name = str(data.get("name") or fpg_dir.name)
    fpg = Fpg(fpg_id=_next_fpg_id, name=fpg_name, path=fpg_dir)
    _next_fpg_id += 1

    image_cache: dict[str, Surface] = {}

    for g in data.get("graphs", []):
        graph_id = int(g["id"])
        alias = g.get("alias")
        if alias is not None and not isinstance(alias, str):
            alias = str(alias)
        image_rel = str(g["image"])

        if image_rel not in image_cache:
            img_path = fpg_dir / image_rel
            if not img_path.is_file():
                raise FileNotFoundError(f"FPG image not found: {img_path}")
            image_cache[image_rel] = _load_image_surface(img_path)

        base_surf = image_cache[image_rel]
        rect_spec = g.get("rect")
        if rect_spec is not None:
            rx, ry, rw, rh = (
                int(rect_spec[0]),
                int(rect_spec[1]),
                int(rect_spec[2]),
                int(rect_spec[3]),
            )
            sprite_surf = base_surf.subsurface(Rect(rx, ry, rw, rh))
        else:
            sprite_surf = base_surf

        cp_map: dict[int, tuple[float, float]] = {}
        raw_cps = g.get("control_points", [])
        if isinstance(raw_cps, list):
            for cp in raw_cps:
                cp_map[int(cp["id"])] = (float(cp["x"]), float(cp["y"]))
        elif isinstance(raw_cps, dict):
            for cp_id, coords in raw_cps.items():
                cp_map[int(cp_id)] = (float(coords[0]), float(coords[1]))

        normal_surf: Surface | None = None
        normal_rel = g.get("normal_map")
        if normal_rel:
            norm_path = fpg_dir / str(normal_rel)
            if norm_path.is_file():
                if str(normal_rel) not in image_cache:
                    image_cache[str(normal_rel)] = _load_image_surface(norm_path)
                base_norm = image_cache[str(normal_rel)]
                if rect_spec is not None:
                    rx, ry, rw, rh = (
                        int(rect_spec[0]),
                        int(rect_spec[1]),
                        int(rect_spec[2]),
                        int(rect_spec[3]),
                    )
                    normal_surf = base_norm.subsurface(Rect(rx, ry, rw, rh))
                else:
                    normal_surf = base_norm

        fpg.add_sprite(
            SpriteEntry(
                id=graph_id,
                surface=sprite_surf,
                alias=alias,
                control_points=cp_map,
                nine_slice=_parse_nine_slice(g.get("nine_slice")),
                normal_map=normal_surf,
            )
        )

    raw_anims = data.get("animations", {})
    if isinstance(raw_anims, dict):
        for anim_name, spec in raw_anims.items():
            if not isinstance(spec, dict):
                continue
            frames = spec.get("frames", [])
            if not isinstance(frames, list) or not frames:
                continue
            fpg.add_animation(
                name=str(anim_name),
                frames=frames,
                fps=float(spec.get("fps", 12.0)),
                loop=bool(spec.get("loop", True)),
                events=spec.get("events") if isinstance(spec.get("events"), dict) else None,
            )

    return register_fpg(fpg)
