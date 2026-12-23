"""3D and 2.5D DIV-style `Process3D` subclass with models, billboards, blob shadows, and 3D colliders."""

from __future__ import annotations

from typing import TYPE_CHECKING, Any

from .math3d import AABB, Vec3, forward_from_euler
from .process import Process

if TYPE_CHECKING:
    from .collision3d import Collider3D
    from .fpg import Fpg
    from .models import Mesh, Model, Shader

VALID_SPRITE_MODES = (None, "quad_upright", "billboard", "cylindrical")


class Process3D(Process):
    """Autonomous DIV-style 3D / 2.5D process with right-handed `(x, y, z)` coordinates.

    Supports both:
    - True 3D rendering via `model` (`.glb`/`.gltf`/`.obj`) or procedural `mesh`.
    - 2.5D sprites in 3D space via `fpg` + `graph` + `sprite_mode`
      (`"quad_upright"`, `"billboard"`, `"cylindrical"`) + optional `blob_shadow`.
    """

    x: float
    y: float
    z: float  # type: ignore[assignment]
    rx: float
    ry: float
    rz: float
    scale_x: float
    scale_y: float
    scale_z: float
    model: Model | str | None
    mesh: Mesh | None
    color: tuple[int, int, int] | tuple[int, int, int, int]
    shader: Shader | None
    cast_shadow: bool
    visible: bool

    # 2.5D sprite-in-3D attributes
    sprite_mode: str | None
    pixels_per_unit: float
    blob_shadow: bool
    blob_shadow_radius: float
    blob_shadow_max_dist: float

    # 3D collision attributes
    collider: Collider3D | None
    collision_layer: int
    collision_mask: int

    def __new__(cls, *args: Any, **kwargs: Any) -> Process3D:
        instance = super().__new__(cls, *args, **kwargs)
        instance.x = 0.0
        instance.y = 0.0
        instance.z = 0.0  # float world coordinate in 3D
        instance.rx = 0.0
        instance.ry = 0.0
        instance.rz = 0.0
        instance.scale_x = 1.0
        instance.scale_y = 1.0
        instance.scale_z = 1.0
        instance.model = None
        instance.mesh = None
        instance.color = (255, 255, 255)
        instance.shader = None
        instance.cast_shadow = True
        instance.visible = True

        instance.sprite_mode = None
        instance.pixels_per_unit = 16.0
        instance.blob_shadow = False
        instance.blob_shadow_radius = 0.45
        instance.blob_shadow_max_dist = 10.0

        instance.collider = None
        instance.collision_layer = 1
        instance.collision_mask = 0xFFFFFFFF
        return instance

    def __init__(
        self,
        *,
        x: float | None = None,
        y: float | None = None,
        z: float | None = None,
        rx: float | None = None,
        ry: float | None = None,
        rz: float | None = None,
        pitch: float | None = None,
        yaw: float | None = None,
        roll: float | None = None,
        scale: float | tuple[float, float, float] | None = None,
        scale_x: float | None = None,
        scale_y: float | None = None,
        scale_z: float | None = None,
        model: Model | str | None = None,
        mesh: Mesh | None = None,
        color: tuple[int, int, int] | tuple[int, int, int, int] | None = None,
        tint: tuple[int, int, int] | tuple[int, int, int, int] | None = None,
        shader: Shader | None = None,
        cast_shadow: bool | None = None,
        visible: bool | None = None,
        fpg: Fpg | int | None = None,
        graph: int | str | None = None,
        sprite_mode: str | None = None,
        pixels_per_unit: float | None = None,
        blob_shadow: bool | None = None,
        blob_shadow_radius: float | None = None,
        flags: int | None = None,
        alpha: int | None = None,
        collider: Collider3D | None = None,
        collision_layer: int | None = None,
        collision_mask: int | None = None,
        priority: int | None = None,
    ) -> None:
        super().__init__(
            x=x,
            y=y,
            graph=graph,
            fpg=fpg,
            alpha=alpha,
            flags=flags,
            priority=priority,
        )
        if z is not None:
            self.z = float(z)
        if rx is not None:
            self.rx = float(rx)
        elif pitch is not None:
            self.rx = float(pitch)
        if ry is not None:
            self.ry = float(ry)
        elif yaw is not None:
            self.ry = float(yaw)
        if rz is not None:
            self.rz = float(rz)
        elif roll is not None:
            self.rz = float(roll)

        if scale is not None:
            self.scale = scale  # type: ignore[assignment]
        if scale_x is not None:
            self.scale_x = float(scale_x)
        if scale_y is not None:
            self.scale_y = float(scale_y)
        if scale_z is not None:
            self.scale_z = float(scale_z)

        if model is not None:
            self.model = model
        if mesh is not None:
            self.mesh = mesh
        if color is not None:
            self.color = color
        elif tint is not None:
            self.color = tint
        if shader is not None:
            self.shader = shader
        if cast_shadow is not None:
            self.cast_shadow = bool(cast_shadow)
        if visible is not None:
            self.visible = bool(visible)

        if sprite_mode is not None:
            if sprite_mode not in VALID_SPRITE_MODES:
                raise ValueError(f"Invalid sprite_mode: {sprite_mode!r}")
            self.sprite_mode = sprite_mode
        if pixels_per_unit is not None:
            self.pixels_per_unit = max(1.0, float(pixels_per_unit))
        if blob_shadow is not None:
            self.blob_shadow = bool(blob_shadow)
        if blob_shadow_radius is not None:
            self.blob_shadow_radius = max(0.05, float(blob_shadow_radius))
        if collider is not None:
            self.collider = collider
        if collision_layer is not None:
            self.collision_layer = int(collision_layer)
        if collision_mask is not None:
            self.collision_mask = int(collision_mask)

    # ---- Convenience Properties ----

    @property
    def pitch(self) -> float:
        return self.rx

    @pitch.setter
    def pitch(self, value: float) -> None:
        self.rx = float(value)

    @property
    def yaw(self) -> float:
        return self.ry

    @yaw.setter
    def yaw(self, value: float) -> None:
        self.ry = float(value)

    @property
    def roll(self) -> float:
        return self.rz

    @roll.setter
    def roll(self, value: float) -> None:
        self.rz = float(value)

    @property
    def tint(self) -> tuple[int, int, int] | tuple[int, int, int, int]:
        return self.color

    @tint.setter
    def tint(self, value: tuple[int, int, int] | tuple[int, int, int, int]) -> None:
        self.color = value

    @property
    def scale(self) -> float:
        return (self.scale_x + self.scale_y + self.scale_z) / 3.0

    @scale.setter
    def scale(self, value: float | tuple[float, float, float] | list[float]) -> None:
        if isinstance(value, (tuple, list)) and len(value) == 3:
            self.scale_x = float(value[0])
            self.scale_y = float(value[1])
            self.scale_z = float(value[2])
        else:
            s = float(value)  # type: ignore[arg-type]
            self.scale_x = s
            self.scale_y = s
            self.scale_z = s

    @property
    def position(self) -> Vec3:
        return Vec3(float(self.x), float(self.y), float(self.z))

    @position.setter
    def position(self, value: Vec3 | tuple[float, float, float] | list[float]) -> None:
        v = Vec3.from_any(value)
        self.x, self.y, self.z = v.x, v.y, v.z

    # ---- Movement & Collision Helpers ----

    def forward_vector(self) -> Vec3:
        return forward_from_euler(self.rx, self.ry)

    def advance_3d(
        self,
        distance: float,
        *,
        yaw: float | None = None,
        pitch: float | None = None,
    ) -> None:
        """Move `(x, y, z)` forward along local `(pitch, yaw)` direction."""
        eff_yaw = self.ry if yaw is None else float(yaw)
        eff_pitch = self.rx if pitch is None else float(pitch)
        fwd = forward_from_euler(eff_pitch, eff_yaw)
        d = float(distance)
        self.x += fwd.x * d
        self.y += fwd.y * d
        self.z += fwd.z * d

    def world_aabb(self) -> AABB | None:
        from .collision3d import _world_collider_aabb

        built = _world_collider_aabb(self)
        return built[0] if built is not None else None

    def collision_3d(self, target: type[Process3D] | Process3D | None = None) -> Process3D | None:
        from .collision3d import collision_3d as _collision_3d

        return _collision_3d(self, target)

    def ground_y(self, max_distance: float = 20.0) -> float | None:
        from .collision3d import ground_height_below

        return ground_height_below(
            self.x,
            self.y,
            self.z,
            max_distance=max_distance,
            ignore=self,
        )

    def enable_physics_3d(
        self,
        *,
        body_type: str = "dynamic",
        shape: str = "box",
        mass: float = 1.0,
        friction: float = 0.7,
        restitution: float = 0.1,
        size: tuple[float, float, float] | None = None,
        radius: float | None = None,
        height: float | None = None,
    ) -> Any:
        """Attach a 3D `rapier3d` rigid body synced with `x/y/z` and `rx/ry/rz`."""
        from .runtime import get_runtime

        rt = get_runtime()
        if rt is None:
            raise RuntimeError("Process3D.enable_physics_3d() requires an active Divyr Runtime")
        return rt.physics_3d.register_body(
            self,
            body_type=body_type,
            shape=shape,
            mass=mass,
            friction=friction,
            restitution=restitution,
            size=size,
            radius=radius,
            height=height,
        )

    def apply_impulse_3d(self, ix: float, iy: float, iz: float) -> bool:
        """Apply a 3D physics impulse to this process's `rapier3d` body."""
        from .runtime import get_runtime

        rt = get_runtime()
        return rt.physics_3d.apply_impulse(self.id, ix, iy, iz) if rt is not None else False

    def set_velocity_3d(self, vx: float, vy: float, vz: float) -> bool:
        """Set the 3D physics linear velocity of this process's `rapier3d` body."""
        from .runtime import get_runtime

        rt = get_runtime()
        return rt.physics_3d.set_velocity(self.id, vx, vy, vz) if rt is not None else False

    # ---- IPC v1.2 Serialization ----

    def _model_label(self) -> str | None:
        if self.model is None:
            if self.mesh is not None:
                return f"mesh:{self.mesh.kind}"
            return None
        if isinstance(self.model, str):
            return self.model
        return str(getattr(self.model, "name", None) or getattr(self.model, "path", ""))

    def to_summary_dict(self) -> dict[str, Any]:
        summary = super().to_summary_dict()
        summary["z"] = round(float(self.z), 3)
        summary["space"] = "billboard" if self.sprite_mode is not None else "3d"
        summary["rot"] = [
            round(float(self.rx), 3),
            round(float(self.ry), 3),
            round(float(self.rz), 3),
        ]
        summary["scale3d"] = [
            round(float(self.scale_x), 3),
            round(float(self.scale_y), 3),
            round(float(self.scale_z), 3),
        ]
        summary["model"] = self._model_label()
        summary["billboard"] = self.sprite_mode
        summary["visible"] = bool(self.visible)
        return summary

    def to_detail_dict(self) -> dict[str, Any]:
        detail = super().to_detail_dict()
        _builtin_3d = {
            "rx",
            "ry",
            "rz",
            "scale_x",
            "scale_y",
            "scale_z",
            "model",
            "mesh",
            "color",
            "shader",
            "cast_shadow",
            "visible",
            "sprite_mode",
            "pixels_per_unit",
            "blob_shadow",
            "blob_shadow_radius",
            "blob_shadow_max_dist",
            "collider",
            "collision_layer",
            "collision_mask",
        }
        for k in _builtin_3d:
            detail["locals"].pop(k, None)
        return detail

    def __repr__(self) -> str:
        return (
            f"<{type(self).__name__} id={self.id} state={self.state.value} "
            f"pos=({self.x:.2f}, {self.y:.2f}, {self.z:.2f}) "
            f"rot=({self.rx:.1f}, {self.ry:.1f}, {self.rz:.1f})>"
        )
