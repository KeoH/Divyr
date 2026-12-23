"""2D Scroll planes, parallax layers, Camera following, and Tilemap JSON loader/collision."""

from __future__ import annotations

import json
import math
from dataclasses import dataclass, field
from pathlib import Path
from typing import TYPE_CHECKING

from .backends.base import Rect, Surface
from .fpg import Fpg, load_fpg
from .paths import resolve_resource_path
from .vfx import CameraShakeState

if TYPE_CHECKING:
    from .process import Process


@dataclass
class TileLayer:
    """Single layer of a Tilemap matching `docs/SPEC.md`."""

    name: str
    tiles: list[list[int]]
    parallax_x: float = 1.0
    parallax_y: float = 1.0
    solid: bool = False


class Tilemap:
    """Multi-layer 2D tilemap loaded from JSON (`*.tilemap.json`)."""

    def __init__(
        self,
        width: int,
        height: int,
        tile_size: int,
        fpg: Fpg | None,
        layers: list[TileLayer],
        version: str = "1.0",
    ) -> None:
        self.version = version
        self.width = int(width)
        self.height = int(height)
        self.tile_size = max(1, int(tile_size))
        self.fpg = fpg
        self.layers = layers

    @property
    def pixel_width(self) -> int:
        return self.width * self.tile_size

    @property
    def pixel_height(self) -> int:
        return self.height * self.tile_size

    @classmethod
    def load(
        cls,
        path: str | Path,
        fpg: Fpg | None = None,
        base_dir: str | Path | None = None,
    ) -> Tilemap:
        extra_bases = [base_dir] if base_dir is not None else []
        map_path = resolve_resource_path(path, extra_bases=extra_bases)
        if not map_path.is_file():
            raise FileNotFoundError(f"Tilemap not found: {map_path}")

        with map_path.open("r", encoding="utf-8") as fh:
            data = json.load(fh)

        width = int(data["width"])
        height = int(data["height"])
        tile_size = int(data["tile_size"])
        version = str(data.get("version", "1.0"))

        resolved_fpg = fpg
        if resolved_fpg is None and data.get("fpg"):
            fpg_bases: list[str | Path] = []
            if base_dir is not None:
                fpg_bases.append(base_dir)
            fpg_bases.extend([map_path.parent, map_path.parent.parent])
            fpg_cand = resolve_resource_path(data["fpg"], extra_bases=fpg_bases)
            if fpg_cand.exists():
                resolved_fpg = load_fpg(fpg_cand)

        layers: list[TileLayer] = []
        for layer_data in data.get("layers", []):
            layers.append(
                TileLayer(
                    name=str(layer_data["name"]),
                    parallax_x=float(layer_data.get("parallax_x", 1.0)),
                    parallax_y=float(layer_data.get("parallax_y", 1.0)),
                    solid=bool(layer_data.get("solid", False)),
                    tiles=[[int(cell) for cell in row] for row in layer_data.get("tiles", [])],
                )
            )

        return cls(
            width=width,
            height=height,
            tile_size=tile_size,
            fpg=resolved_fpg,
            layers=layers,
            version=version,
        )

    def tile_at_grid(self, col: int, row: int, layer_name: str | None = None) -> int:
        if col < 0 or row < 0 or col >= self.width or row >= self.height:
            return 0
        for layer in self.layers:
            if layer_name is not None and layer.name != layer_name:
                continue
            if row < len(layer.tiles) and col < len(layer.tiles[row]):
                val = layer.tiles[row][col]
                if val != 0 or layer_name is not None:
                    return val
        return 0

    def tile_at(self, world_x: float, world_y: float, layer_name: str | None = None) -> int:
        col = math.floor(world_x / self.tile_size)
        row = math.floor(world_y / self.tile_size)
        return self.tile_at_grid(col, row, layer_name=layer_name)

    def is_solid(self, world_x: float, world_y: float) -> bool:
        """Return True if `(world_x, world_y)` falls on a non-zero tile in any solid layer."""
        col = math.floor(world_x / self.tile_size)
        row = math.floor(world_y / self.tile_size)
        if col < 0 or row < 0 or col >= self.width or row >= self.height:
            return False
        for layer in self.layers:
            if not layer.solid:
                continue
            if row < len(layer.tiles) and col < len(layer.tiles[row]):
                if layer.tiles[row][col] != 0:
                    return True
        return False

    def collides_rect(self, x: float, y: float, width: float, height: float) -> bool:
        """Return True if the world-space AABB overlaps any solid tile."""
        if width <= 0 or height <= 0:
            return self.is_solid(x, y)
        ts = self.tile_size
        min_col = max(0, math.floor(x / ts))
        max_col = min(self.width - 1, math.floor((x + width - 0.001) / ts))
        min_row = max(0, math.floor(y / ts))
        max_row = min(self.height - 1, math.floor((y + height - 0.001) / ts))
        if min_col > max_col or min_row > max_row:
            return False
        for layer in self.layers:
            if not layer.solid:
                continue
            for row in range(min_row, max_row + 1):
                if row >= len(layer.tiles):
                    continue
                tile_row = layer.tiles[row]
                for col in range(min_col, max_col + 1):
                    if col < len(tile_row) and tile_row[col] != 0:
                        return True
        return False

    def render(
        self,
        surface: Surface,
        camera_x: float,
        camera_y: float,
        viewport: Rect,
    ) -> None:
        if self.fpg is None:
            return
        ts = self.tile_size
        for layer in self.layers:
            ox = camera_x * layer.parallax_x
            oy = camera_y * layer.parallax_y

            min_col = max(0, math.floor(ox / ts))
            max_col = min(self.width - 1, math.floor((ox + viewport.width) / ts) + 1)
            min_row = max(0, math.floor(oy / ts))
            max_row = min(self.height - 1, math.floor((oy + viewport.height) / ts) + 1)

            for row in range(min_row, max_row + 1):
                if row >= len(layer.tiles):
                    continue
                tile_row = layer.tiles[row]
                draw_y = round(viewport.top + row * ts - oy)
                for col in range(min_col, max_col + 1):
                    if col >= len(tile_row):
                        continue
                    gid = tile_row[col]
                    if gid == 0:
                        continue
                    sprite = self.fpg.get(gid)
                    if sprite is None:
                        continue
                    draw_x = round(viewport.left + col * ts - ox)
                    surface.blit(sprite.surface, (draw_x, draw_y))


@dataclass
class Camera:
    """2D Camera with target following, deadzone margins, smoothing, and world bounds."""

    width: int
    height: int
    x: float = 0.0
    y: float = 0.0
    target: Process | None = None
    smoothing: float = 1.0
    margin_x: float = 0.0
    margin_y: float = 0.0
    bounds: tuple[float, float, float, float] | None = None
    _shake: CameraShakeState = field(default_factory=CameraShakeState, repr=False)

    def shake(self, intensity: float, duration_frames: int, decay: float = 0.9) -> None:
        """Trigger decaying 2D camera shake without mutating base `(x, y)`."""
        self._shake.trigger(intensity, duration_frames, decay=decay)

    @property
    def render_x(self) -> float:
        return self.x + self._shake.offset_x

    @property
    def render_y(self) -> float:
        return self.y + self._shake.offset_y

    def update(self) -> None:
        self._shake.update()
        if self.target is not None:
            tx = float(self.target.x)
            ty = float(self.target.y)

            center_x = self.x + self.width / 2.0
            center_y = self.y + self.height / 2.0

            desired_x = self.x
            desired_y = self.y

            dx = tx - center_x
            if abs(dx) > self.margin_x:
                desired_x = self.x + (dx - math.copysign(self.margin_x, dx))

            dy = ty - center_y
            if abs(dy) > self.margin_y:
                desired_y = self.y + (dy - math.copysign(self.margin_y, dy))

            alpha = max(0.0, min(1.0, float(self.smoothing)))
            self.x += (desired_x - self.x) * alpha
            self.y += (desired_y - self.y) * alpha

        if self.bounds is not None:
            min_x, min_y, max_x, max_y = self.bounds
            max_cam_x = max(min_x, max_x - self.width)
            max_cam_y = max(min_y, max_y - self.height)
            self.x = max(min_x, min(self.x, max_cam_x))
            self.y = max(min_y, min(self.y, max_cam_y))


@dataclass
class ScrollLayer:
    """Parallax image plane with optional infinite tiling and auto-scroll."""

    surface: Surface
    parallax_x: float = 1.0
    parallax_y: float = 1.0
    tile_x: bool = True
    tile_y: bool = False
    offset_x: float = 0.0
    offset_y: float = 0.0
    auto_speed_x: float = 0.0
    auto_speed_y: float = 0.0

    def update(self) -> None:
        self.offset_x += self.auto_speed_x
        self.offset_y += self.auto_speed_y

    def render(
        self,
        target: Surface,
        camera_x: float,
        camera_y: float,
        viewport: Rect,
    ) -> None:
        sw, sh = self.surface.get_size()
        if sw <= 0 or sh <= 0:
            return

        ox = (camera_x * self.parallax_x) + self.offset_x
        oy = (camera_y * self.parallax_y) + self.offset_y

        if self.tile_x:
            start_x = viewport.left - (int(math.floor(ox)) % sw)
            xs = list(range(start_x, viewport.right, sw))
        else:
            xs = [round(viewport.left - ox)]

        if self.tile_y:
            start_y = viewport.top - (int(math.floor(oy)) % sh)
            ys = list(range(start_y, viewport.bottom, sh))
        else:
            ys = [round(viewport.top - oy)]

        for y in ys:
            for x in xs:
                target.blit(self.surface, (x, y))


@dataclass
class Scroll:
    """A 2D scroll plane combining a Camera, parallax image layers, and an optional Tilemap."""

    id: int
    camera: Camera
    region: int = 0
    layers: list[ScrollLayer] = field(default_factory=list)
    tilemap: Tilemap | None = None

    def add_layer(
        self,
        surface: Surface,
        parallax_x: float = 1.0,
        parallax_y: float = 1.0,
        tile_x: bool = True,
        tile_y: bool = False,
        auto_speed_x: float = 0.0,
        auto_speed_y: float = 0.0,
    ) -> ScrollLayer:
        layer = ScrollLayer(
            surface=surface,
            parallax_x=parallax_x,
            parallax_y=parallax_y,
            tile_x=tile_x,
            tile_y=tile_y,
            auto_speed_x=auto_speed_x,
            auto_speed_y=auto_speed_y,
        )
        self.layers.append(layer)
        return layer

    def set_tilemap(self, tilemap: Tilemap, set_bounds: bool = True) -> None:
        self.tilemap = tilemap
        if set_bounds:
            self.camera.bounds = (0.0, 0.0, float(tilemap.pixel_width), float(tilemap.pixel_height))

    def update(self) -> None:
        for layer in self.layers:
            layer.update()
        self.camera.update()

    def render(self, surface: Surface, viewport: Rect) -> None:
        surface.set_clip(viewport)
        cx, cy = self.camera.render_x, self.camera.render_y
        for layer in self.layers:
            layer.render(surface, cx, cy, viewport)
        if self.tilemap is not None:
            self.tilemap.render(surface, cx, cy, viewport)


class ScrollManager:
    """Manages active Scroll planes."""

    def __init__(self, default_width: int = 320, default_height: int = 240) -> None:
        self.default_width = default_width
        self.default_height = default_height
        self._scrolls: dict[int, Scroll] = {}

    def start_scroll(
        self,
        scroll_id: int = 0,
        region: int = 0,
        width: int | None = None,
        height: int | None = None,
        tilemap: Tilemap | None = None,
        target: Process | None = None,
        smoothing: float = 1.0,
    ) -> Scroll:
        cam = Camera(
            width=width or self.default_width,
            height=height or self.default_height,
            target=target,
            smoothing=smoothing,
        )
        scroll = Scroll(id=scroll_id, camera=cam, region=region)
        if tilemap is not None:
            scroll.set_tilemap(tilemap)
        self._scrolls[scroll_id] = scroll
        return scroll

    def stop_scroll(self, scroll_id: int = 0) -> None:
        self._scrolls.pop(scroll_id, None)

    def get(self, scroll_id: int = 0) -> Scroll | None:
        return self._scrolls.get(scroll_id)

    def iter_scrolls(self) -> list[Scroll]:
        return [self._scrolls[sid] for sid in sorted(self._scrolls.keys())]

    def update(self) -> None:
        for scroll in self._scrolls.values():
            scroll.update()

    def render(self, surface: Surface, regions: dict[int, Rect]) -> None:
        for sid in sorted(self._scrolls.keys()):
            scroll = self._scrolls[sid]
            viewport = regions.get(scroll.region, regions[0])
            scroll.render(surface, viewport)

    def clear(self) -> None:
        self._scrolls.clear()
