"""3D Scene state: `Camera3D`, `Light3D`, `FogConfig`, `Skybox`, `DebugDraw3D`, and `Scene3D`."""

from __future__ import annotations

import math
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, Iterable

from .math3d import Vec3, forward_from_euler
from .vfx import CameraShakeState

if TYPE_CHECKING:
    from .process import Process


class Camera3D:
    """3D perspective or orthographic camera with follow, orbit, and FPS helpers."""

    def __init__(
        self,
        position: Vec3 | Iterable[float] = (0.0, 4.0, 10.0),
        target: Vec3 | Iterable[float] = (0.0, 0.0, 0.0),
        up: Vec3 | Iterable[float] = (0.0, 1.0, 0.0),
        *,
        fov: float = 45.0,
        projection: str = "perspective",
        near: float = 0.1,
        far: float = 1000.0,
    ) -> None:
        self.position: Vec3 = Vec3.from_any(position)
        self.target: Vec3 = Vec3.from_any(target)
        self.up: Vec3 = Vec3.from_any(up)
        self.fov: float = float(fov)
        self.projection: str = (
            "orthographic" if str(projection).lower() == "orthographic" else "perspective"
        )
        self.near: float = max(0.001, float(near))
        self.far: float = max(self.near + 1.0, float(far))

        # Optional persistent follow state (updated each frame by Scene3D.update())
        self._follow_target: Process | None = None
        self._follow_offset: Vec3 = Vec3(0.0, 4.0, 10.0)
        self._follow_look_offset: Vec3 = Vec3(0.0, 1.0, 0.0)
        self._follow_smoothing: float = 1.0
        self._follow_lock_z: float | None = None
        self._shake: CameraShakeState = CameraShakeState()

    def shake(self, intensity: float, duration_frames: int, decay: float = 0.9) -> None:
        """Trigger decaying 3D camera shake."""
        self._shake.trigger(intensity, duration_frames, decay=decay)

    @property
    def render_position(self) -> Vec3:
        return Vec3(
            self.position.x + self._shake.offset_x,
            self.position.y + self._shake.offset_y,
            self.position.z + self._shake.offset_z,
        )

    @property
    def render_target(self) -> Vec3:
        return Vec3(
            self.target.x + self._shake.offset_x * 0.5,
            self.target.y + self._shake.offset_y * 0.5,
            self.target.z + self._shake.offset_z * 0.5,
        )

    def follow(
        self,
        target: Process | Vec3 | Iterable[float],
        offset: Vec3 | Iterable[float] = (0.0, 4.0, 10.0),
        look_offset: Vec3 | Iterable[float] = (0.0, 1.0, 0.0),
        smoothing: float = 0.15,
        *,
        lock_z: float | None = None,
        bind: bool = True,
    ) -> Camera3D:
        """Follow a `Process`/`Process3D` or position with smooth damping.

        When `target` is a `Process` and `bind=True`, the camera automatically tracks it
        each frame inside `Scene3D.update()`.
        """
        off = Vec3.from_any(offset)
        look_off = Vec3.from_any(look_offset)
        alpha = max(0.0, min(1.0, float(smoothing)))

        if hasattr(target, "x") and hasattr(target, "y") and hasattr(target, "z"):
            if bind:
                self._follow_target = target  # type: ignore[assignment]
                self._follow_offset = off
                self._follow_look_offset = look_off
                self._follow_smoothing = alpha
                self._follow_lock_z = lock_z
            tpos = Vec3(float(target.x), float(target.y), float(target.z))  # type: ignore[union-attr]
        else:
            if bind:
                self._follow_target = None
            tpos = Vec3.from_any(target)  # type: ignore[arg-type]

        desired_pos = tpos + off
        desired_tgt = tpos + look_off
        if lock_z is not None:
            desired_pos.z = float(lock_z)
            desired_tgt.z = 0.0

        self.position = self.position.lerp(desired_pos, alpha)
        self.target = self.target.lerp(desired_tgt, alpha)
        return self

    def unfollow(self) -> None:
        self._follow_target = None

    def orbit(
        self,
        target: Process | Vec3 | Iterable[float],
        yaw_deg: float,
        pitch_deg: float,
        distance: float,
        *,
        look_offset: Vec3 | Iterable[float] = (0.0, 0.0, 0.0),
    ) -> Camera3D:
        """Position the camera on a sphere around `target` at `(yaw_deg, pitch_deg, distance)`."""
        if hasattr(target, "x") and hasattr(target, "y") and hasattr(target, "z"):
            base = Vec3(float(target.x), float(target.y), float(target.z))  # type: ignore[union-attr]
        else:
            base = Vec3.from_any(target)  # type: ignore[arg-type]
        look_pt = base + Vec3.from_any(look_offset)
        dist = max(0.05, float(distance))
        yaw = math.radians(yaw_deg)
        pitch = math.radians(max(-89.0, min(89.0, pitch_deg)))
        cos_p = math.cos(pitch)
        offset = Vec3(
            math.sin(yaw) * cos_p * dist,
            math.sin(pitch) * dist,
            math.cos(yaw) * cos_p * dist,
        )
        self.target = look_pt
        self.position = look_pt + offset
        self.up = Vec3(0.0, 1.0, 0.0)
        return self

    def fps_look(
        self,
        origin: Vec3 | Iterable[float],
        yaw_deg: float,
        pitch_deg: float,
    ) -> Camera3D:
        """Orient a first-person camera from `origin` looking along `(yaw_deg, pitch_deg)`."""
        pos = Vec3.from_any(origin)
        clamped_pitch = max(-89.0, min(89.0, float(pitch_deg)))
        fwd = forward_from_euler(clamped_pitch, float(yaw_deg))
        self.position = pos
        self.target = pos + fwd
        self.up = Vec3(0.0, 1.0, 0.0)
        return self

    def update(self) -> None:
        self._shake.update()
        if self._follow_target is not None:
            self.follow(
                self._follow_target,
                offset=self._follow_offset,
                look_offset=self._follow_look_offset,
                smoothing=self._follow_smoothing,
                lock_z=self._follow_lock_z,
                bind=False,
            )

    def to_ipc_dict(self) -> dict[str, Any]:
        return {
            "position": self.position.to_list(3),
            "target": self.target.to_list(3),
            "up": self.up.to_list(3),
            "fov": round(float(self.fov), 3),
            "projection": self.projection,
            "near": round(float(self.near), 4),
            "far": round(float(self.far), 3),
        }


@dataclass
class Light3D:
    """3D scene light matching `protocol/schema.json` `Light3DState`."""

    kind: str = "directional"  # "ambient", "directional", "point", "spot"
    position: Vec3 = field(default_factory=lambda: Vec3(0.0, 10.0, 0.0))
    direction: Vec3 = field(default_factory=lambda: Vec3(-0.4, -1.0, -0.3))
    color: tuple[int, int, int] = (255, 255, 255)
    intensity: float = 1.0
    enabled: bool = True
    name: str | None = None
    range: float = 25.0
    cast_shadows: bool = False
    shadow_bias: float = 0.005

    def __post_init__(self) -> None:
        self.position = Vec3.from_any(self.position)
        self.direction = Vec3.from_any(self.direction)
        k = str(self.kind).lower()
        self.kind = k if k in ("ambient", "directional", "point", "spot") else "directional"
        self.color = (
            max(0, min(255, int(self.color[0]))),
            max(0, min(255, int(self.color[1]))),
            max(0, min(255, int(self.color[2]))),
        )
        self.intensity = float(self.intensity)
        self.enabled = bool(self.enabled)

    def to_ipc_dict(self) -> dict[str, Any]:
        return {
            "name": self.name,
            "kind": self.kind,
            "position": self.position.to_list(3),
            "direction": self.direction.to_list(3),
            "color": [int(self.color[0]), int(self.color[1]), int(self.color[2])],
            "intensity": round(float(self.intensity), 3),
            "enabled": bool(self.enabled),
        }


@dataclass
class FogConfig:
    """3D distance fog configuration."""

    enabled: bool = True
    color: tuple[int, int, int] = (20, 24, 36)
    density: float = 0.02
    start: float = 15.0
    end: float = 80.0

    def __post_init__(self) -> None:
        self.color = (
            max(0, min(255, int(self.color[0]))),
            max(0, min(255, int(self.color[1]))),
            max(0, min(255, int(self.color[2]))),
        )

    def to_ipc_dict(self) -> dict[str, Any]:
        return {
            "enabled": bool(self.enabled),
            "color": [int(self.color[0]), int(self.color[1]), int(self.color[2])],
            "density": round(float(self.density), 4),
            "start": round(float(self.start), 3),
            "end": round(float(self.end), 3),
        }


@dataclass
class Skybox:
    """Simple gradient or textured skybox background for 3D scenes."""

    top_color: tuple[int, int, int] = (24, 34, 64)
    bottom_color: tuple[int, int, int] = (92, 148, 212)
    texture_path: str | None = None
    enabled: bool = True


@dataclass
class DebugDraw3D:
    """Live 3D debug visualization flags (controlled via API or IPC `set_debug_draw_3d`)."""

    wireframe: bool = False
    colliders: bool = False
    grid: bool = False
    axes: bool = False
    raycasts: bool = False

    def update(self, **kwargs: Any) -> None:
        for key in ("wireframe", "colliders", "grid", "axes", "raycasts"):
            if key in kwargs and kwargs[key] is not None:
                setattr(self, key, bool(kwargs[key]))

    def to_ipc_dict(self) -> dict[str, bool]:
        return {
            "wireframe": bool(self.wireframe),
            "colliders": bool(self.colliders),
            "grid": bool(self.grid),
            "axes": bool(self.axes),
            "raycasts": bool(self.raycasts),
        }


class Scene3D:
    """Container for active 3D camera, lights, fog, skybox, and debug draw state."""

    def __init__(self) -> None:
        self.active_camera: Camera3D | None = None
        self.lights: list[Light3D] = []
        self.fog: FogConfig | None = None
        self.skybox: Skybox | None = None
        self.debug_draw: DebugDraw3D = DebugDraw3D()
        self.ambient_color: tuple[int, int, int] = (90, 95, 110)

    def set_camera(self, camera: Camera3D | None) -> Camera3D | None:
        self.active_camera = camera
        return camera

    def add_light(self, light: Light3D) -> Light3D:
        self.lights.append(light)
        return light

    def clear_lights(self) -> None:
        self.lights.clear()

    def set_fog(self, fog: FogConfig | None) -> FogConfig | None:
        self.fog = fog
        return fog

    def update(self) -> None:
        if self.active_camera is not None:
            self.active_camera.update()

    def to_ipc_dict(self) -> dict[str, Any]:
        from .models import get_loaded_models, get_loaded_shaders

        return {
            "active_camera": (
                self.active_camera.to_ipc_dict() if self.active_camera is not None else None
            ),
            "lights": [lt.to_ipc_dict() for lt in self.lights],
            "fog": self.fog.to_ipc_dict() if self.fog is not None else None,
            "debug_draw": self.debug_draw.to_ipc_dict(),
            "models_loaded": len(get_loaded_models()),
            "shaders_loaded": len(get_loaded_shaders()),
        }
