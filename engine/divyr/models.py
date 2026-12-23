"""3D Models, procedural Meshes, GLSL Shaders, and pure-Python glTF/GLB marker parser."""

from __future__ import annotations

import json
import math
import struct
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from .math3d import AABB, Vec3, quat_to_euler_deg
from .paths import resolve_resource_path


@dataclass
class GlbMarker:
    """Named node / empty / collider parsed from a `.glb` or `.gltf` scene."""

    name: str
    position: tuple[float, float, float] = (0.0, 0.0, 0.0)
    rotation: tuple[float, float, float, float] = (0.0, 0.0, 0.0, 1.0)  # quaternion (x,y,z,w)
    euler_deg: tuple[float, float, float] = (0.0, 0.0, 0.0)  # (rx, ry, rz) degrees
    scale: tuple[float, float, float] = (1.0, 1.0, 1.0)
    extras: dict[str, Any] = field(default_factory=dict)
    has_mesh: bool = False
    mesh_bounds: AABB | None = None

    @property
    def x(self) -> float:
        return self.position[0]

    @property
    def y(self) -> float:
        return self.position[1]

    @property
    def z(self) -> float:
        return self.position[2]


@dataclass
class Mesh:
    """Descriptor for a procedural or loaded 3D mesh (CPU-safe, lazily uploaded to GPU)."""

    kind: str  # "cube", "plane", "sphere", "cylinder", "custom"
    params: dict[str, Any] = field(default_factory=dict)
    bounds: AABB = field(
        default_factory=lambda: AABB(Vec3(-0.5, -0.5, -0.5), Vec3(0.5, 0.5, 0.5))
    )
    triangle_count: int = 12
    _gpu_mesh: Any = field(default=None, repr=False, compare=False)


def create_cube_mesh(width: float = 1.0, height: float = 1.0, length: float = 1.0) -> Mesh:
    w, h, l = abs(float(width)), abs(float(height)), abs(float(length))
    return Mesh(
        kind="cube",
        params={"width": w, "height": h, "length": l},
        bounds=AABB.from_center_size(Vec3.zero(), Vec3(w, h, l)),
        triangle_count=12,
    )


def create_plane_mesh(
    width: float = 10.0,
    length: float = 10.0,
    res_x: int = 1,
    res_z: int = 1,
) -> Mesh:
    w, l = abs(float(width)), abs(float(length))
    rx, rz = max(1, int(res_x)), max(1, int(res_z))
    return Mesh(
        kind="plane",
        params={"width": w, "length": l, "res_x": rx, "res_z": rz},
        bounds=AABB.from_center_size(Vec3.zero(), Vec3(w, 0.02, l)),
        triangle_count=rx * rz * 2,
    )


def create_sphere_mesh(radius: float = 0.5, rings: int = 16, slices: int = 16) -> Mesh:
    r = abs(float(radius))
    rg, sl = max(4, int(rings)), max(4, int(slices))
    return Mesh(
        kind="sphere",
        params={"radius": r, "rings": rg, "slices": sl},
        bounds=AABB.from_center_size(Vec3.zero(), Vec3(r * 2.0, r * 2.0, r * 2.0)),
        triangle_count=rg * sl * 2,
    )


def create_cylinder_mesh(radius: float = 0.5, height: float = 1.0, slices: int = 16) -> Mesh:
    r, h = abs(float(radius)), abs(float(height))
    sl = max(4, int(slices))
    return Mesh(
        kind="cylinder",
        params={"radius": r, "height": h, "slices": sl},
        bounds=AABB(Vec3(-r, 0.0, -r), Vec3(r, h, r)),
        triangle_count=sl * 4,
    )


@dataclass
class Model:
    """3D model loaded from `.glb`/`.gltf`/`.obj` or built from a procedural `Mesh`."""

    name: str
    path: Path | None = None
    mesh: Mesh | None = None
    bounds: AABB = field(
        default_factory=lambda: AABB(Vec3(-0.5, -0.5, -0.5), Vec3(0.5, 0.5, 0.5))
    )
    triangle_count: int = 0
    markers: list[GlbMarker] = field(default_factory=list)
    _gpu_model: Any = field(default=None, repr=False, compare=False)
    _gpu_backend_id: int = field(default=0, repr=False, compare=False)

    @classmethod
    def from_mesh(cls, mesh: Mesh, name: str | None = None) -> Model:
        return cls(
            name=name or f"mesh:{mesh.kind}",
            path=None,
            mesh=mesh,
            bounds=mesh.bounds,
            triangle_count=mesh.triangle_count,
        )


def create_cube_model(
    width: float = 1.0,
    height: float = 1.0,
    length: float = 1.0,
    name: str = "cube",
) -> Model:
    return Model.from_mesh(create_cube_mesh(width, height, length), name=name)


def create_plane_model(
    width: float = 10.0,
    length: float = 10.0,
    res_x: int = 1,
    res_z: int = 1,
    name: str = "plane",
) -> Model:
    return Model.from_mesh(create_plane_mesh(width, length, res_x, res_z), name=name)


def create_sphere_model(
    radius: float = 0.5,
    rings: int = 16,
    slices: int = 16,
    name: str = "sphere",
) -> Model:
    return Model.from_mesh(create_sphere_mesh(radius, rings, slices), name=name)


def create_cylinder_model(
    radius: float = 0.5,
    height: float = 1.0,
    slices: int = 16,
    name: str = "cylinder",
) -> Model:
    return Model.from_mesh(create_cylinder_mesh(radius, height, slices), name=name)


@dataclass
class Shader:
    """GLSL shader pair (vertex and/or fragment) with live uniform storage and hot-reload."""

    name: str
    vs_path: Path | None = None
    fs_path: Path | None = None
    vs_source: str | None = None
    fs_source: str | None = None
    uniforms: dict[str, Any] = field(default_factory=dict)
    _gpu_shader: Any = field(default=None, repr=False, compare=False)
    _gpu_backend_id: int = field(default=0, repr=False, compare=False)
    _needs_reload: bool = field(default=False, repr=False, compare=False)

    def set_uniform(self, name: str, value: Any) -> None:
        self.uniforms[str(name)] = value

    def mark_reload(self) -> None:
        self._needs_reload = True


# ---- Pure-Python glTF / GLB Marker & Bounds Parser ----


def _quat_mul(
    a: tuple[float, float, float, float],
    b: tuple[float, float, float, float],
) -> tuple[float, float, float, float]:
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return (
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    )


def _quat_rotate_vec(
    q: tuple[float, float, float, float],
    v: tuple[float, float, float],
) -> tuple[float, float, float]:
    qx, qy, qz, qw = q
    vx, vy, vz = v
    # t = 2 * cross(q.xyz, v)
    tx = 2.0 * (qy * vz - qz * vy)
    ty = 2.0 * (qz * vx - qx * vz)
    tz = 2.0 * (qx * vy - qy * vx)
    # v' = v + qw * t + cross(q.xyz, t)
    return (
        vx + qw * tx + (qy * tz - qz * ty),
        vy + qw * ty + (qz * tx - qx * tz),
        vz + qw * tz + (qx * ty - qy * tx),
    )


def _load_gltf_json(path: Path) -> dict[str, Any]:
    raw = path.read_bytes()
    if len(raw) >= 20 and raw[:4] == b"glTF":
        # Binary GLB container: 12-byte header + chunks
        _magic, _version, total_len = struct.unpack_from("<4sII", raw, 0)
        offset = 12
        limit = min(len(raw), total_len)
        while offset + 8 <= limit:
            chunk_len, chunk_type = struct.unpack_from("<II", raw, offset)
            offset += 8
            chunk_data = raw[offset : offset + chunk_len]
            offset += chunk_len
            if chunk_type == 0x4E4F534A:  # "JSON"
                return json.loads(chunk_data.decode("utf-8").rstrip("\x00 "))
        raise ValueError(f"GLB file has no JSON chunk: {path}")
    return json.loads(raw.decode("utf-8"))


def _compute_mesh_bounds_from_gltf(gltf: dict[str, Any], mesh_idx: int) -> tuple[AABB | None, int]:
    meshes = gltf.get("meshes", [])
    accessors = gltf.get("accessors", [])
    if not (0 <= mesh_idx < len(meshes)):
        return (None, 0)
    mesh = meshes[mesh_idx]
    min_x = min_y = min_z = math.inf
    max_x = max_y = max_z = -math.inf
    tris = 0
    found = False
    for prim in mesh.get("primitives", []):
        attrs = prim.get("attributes", {})
        pos_idx = attrs.get("POSITION")
        if pos_idx is not None and 0 <= pos_idx < len(accessors):
            acc = accessors[pos_idx]
            mn = acc.get("min")
            mx = acc.get("max")
            if mn and mx and len(mn) >= 3 and len(mx) >= 3:
                found = True
                min_x = min(min_x, float(mn[0]))
                min_y = min(min_y, float(mn[1]))
                min_z = min(min_z, float(mn[2]))
                max_x = max(max_x, float(mx[0]))
                max_y = max(max_y, float(mx[1]))
                max_z = max(max_z, float(mx[2]))
            indices_idx = prim.get("indices")
            if indices_idx is not None and 0 <= indices_idx < len(accessors):
                tris += int(accessors[indices_idx].get("count", 0)) // 3
            else:
                tris += int(acc.get("count", 0)) // 3
    if not found:
        return (None, tris)
    return (AABB(Vec3(min_x, min_y, min_z), Vec3(max_x, max_y, max_z)), tris)


def _transform_aabb(
    aabb: AABB,
    pos: tuple[float, float, float],
    rot: tuple[float, float, float, float],
    scale: tuple[float, float, float],
) -> AABB:
    xs = (aabb.min_point.x, aabb.max_point.x)
    ys = (aabb.min_point.y, aabb.max_point.y)
    zs = (aabb.min_point.z, aabb.max_point.z)
    out_min = [math.inf, math.inf, math.inf]
    out_max = [-math.inf, -math.inf, -math.inf]
    for cx in xs:
        for cy in ys:
            for cz in zs:
                sx, sy, sz = cx * scale[0], cy * scale[1], cz * scale[2]
                rx, ry, rz = _quat_rotate_vec(rot, (sx, sy, sz))
                wx, wy, wz = rx + pos[0], ry + pos[1], rz + pos[2]
                out_min[0] = min(out_min[0], wx)
                out_min[1] = min(out_min[1], wy)
                out_min[2] = min(out_min[2], wz)
                out_max[0] = max(out_max[0], wx)
                out_max[1] = max(out_max[1], wy)
                out_max[2] = max(out_max[2], wz)
    return AABB(Vec3(*out_min), Vec3(*out_max))


def _parse_obj_stats(path: Path) -> tuple[AABB, int]:
    min_x = min_y = min_z = math.inf
    max_x = max_y = max_z = -math.inf
    tris = 0
    found = False
    with path.open("r", encoding="utf-8", errors="ignore") as fh:
        for line in fh:
            if line.startswith("v "):
                parts = line.split()
                if len(parts) >= 4:
                    x, y, z = float(parts[1]), float(parts[2]), float(parts[3])
                    found = True
                    min_x = min(min_x, x)
                    min_y = min(min_y, y)
                    min_z = min(min_z, z)
                    max_x = max(max_x, x)
                    max_y = max(max_y, y)
                    max_z = max(max_z, z)
            elif line.startswith("f "):
                verts = len(line.split()) - 1
                if verts >= 3:
                    tris += verts - 2
    if not found:
        return (AABB(Vec3(-0.5, -0.5, -0.5), Vec3(0.5, 0.5, 0.5)), tris)
    return (AABB(Vec3(min_x, min_y, min_z), Vec3(max_x, max_y, max_z)), tris)


def parse_glb_markers(path: str | Path) -> list[GlbMarker]:
    """Parse named nodes/empties/colliders from a `.glb` or `.gltf` file in pure Python."""
    resolved = resolve_resource_path(path)
    if not resolved.is_file():
        raise FileNotFoundError(f"3D model not found: {resolved}")

    if resolved.suffix.lower() not in (".glb", ".gltf"):
        return []

    gltf = _load_gltf_json(resolved)
    nodes = gltf.get("nodes", [])
    if not nodes:
        return []

    # Determine root nodes from default scene (or all nodes without a parent)
    child_set: set[int] = set()
    for n in nodes:
        for c in n.get("children", []):
            child_set.add(int(c))

    scenes = gltf.get("scenes", [])
    scene_idx = int(gltf.get("scene", 0))
    if scenes and 0 <= scene_idx < len(scenes) and scenes[scene_idx].get("nodes"):
        roots = [int(i) for i in scenes[scene_idx]["nodes"]]
    else:
        roots = [i for i in range(len(nodes)) if i not in child_set]

    markers: list[GlbMarker] = []

    def _visit(
        node_idx: int,
        parent_pos: tuple[float, float, float],
        parent_rot: tuple[float, float, float, float],
        parent_scale: tuple[float, float, float],
    ) -> None:
        if not (0 <= node_idx < len(nodes)):
            return
        node = nodes[node_idx]
        t_raw = node.get("translation", [0.0, 0.0, 0.0])
        r_raw = node.get("rotation", [0.0, 0.0, 0.0, 1.0])
        s_raw = node.get("scale", [1.0, 1.0, 1.0])

        # Support 4x4 column-major matrix fallback if TRS omitted
        if "matrix" in node and len(node["matrix"]) == 16:
            m = [float(v) for v in node["matrix"]]
            lt = (m[12], m[13], m[14])
            sx = math.sqrt(m[0] * m[0] + m[1] * m[1] + m[2] * m[2]) or 1.0
            sy = math.sqrt(m[4] * m[4] + m[5] * m[5] + m[6] * m[6]) or 1.0
            sz = math.sqrt(m[8] * m[8] + m[9] * m[9] + m[10] * m[10]) or 1.0
            ls = (sx, sy, sz)
            lr = (0.0, 0.0, 0.0, 1.0)
        else:
            lt = (float(t_raw[0]), float(t_raw[1]), float(t_raw[2]))
            lr = (float(r_raw[0]), float(r_raw[1]), float(r_raw[2]), float(r_raw[3]))
            ls = (float(s_raw[0]), float(s_raw[1]), float(s_raw[2]))

        scaled_t = (lt[0] * parent_scale[0], lt[1] * parent_scale[1], lt[2] * parent_scale[2])
        rot_t = _quat_rotate_vec(parent_rot, scaled_t)
        world_pos = (
            parent_pos[0] + rot_t[0],
            parent_pos[1] + rot_t[1],
            parent_pos[2] + rot_t[2],
        )
        world_rot = _quat_mul(parent_rot, lr)
        world_scale = (
            parent_scale[0] * ls[0],
            parent_scale[1] * ls[1],
            parent_scale[2] * ls[2],
        )

        mesh_idx = node.get("mesh")
        has_mesh = mesh_idx is not None
        mesh_bounds: AABB | None = None
        if has_mesh:
            local_aabb, _ = _compute_mesh_bounds_from_gltf(gltf, int(mesh_idx))
            if local_aabb is not None:
                mesh_bounds = _transform_aabb(local_aabb, world_pos, world_rot, world_scale)

        name = str(node.get("name") or f"node_{node_idx}")
        extras = node.get("extras")
        extras_dict = dict(extras) if isinstance(extras, dict) else {}

        markers.append(
            GlbMarker(
                name=name,
                position=world_pos,
                rotation=world_rot,
                euler_deg=quat_to_euler_deg(*world_rot),
                scale=world_scale,
                extras=extras_dict,
                has_mesh=has_mesh,
                mesh_bounds=mesh_bounds,
            )
        )

        for child_idx in node.get("children", []):
            _visit(int(child_idx), world_pos, world_rot, world_scale)

    for r_idx in roots:
        _visit(r_idx, (0.0, 0.0, 0.0), (0.0, 0.0, 0.0, 1.0), (1.0, 1.0, 1.0))

    return markers


# ---- Global Registries ----

_model_registry: dict[str, Model] = {}
_shader_registry: dict[str, Shader] = {}


def reset_model_registry() -> None:
    _model_registry.clear()
    _shader_registry.clear()


def get_loaded_models() -> list[Model]:
    return list(_model_registry.values())


def get_loaded_shaders() -> list[Shader]:
    return list(_shader_registry.values())


def load_model(path: str | Path) -> Model:
    """Load a 3D model (`.glb`, `.gltf`, `.obj`) with frozen-bundle resolution and lazy GPU upload."""
    resolved = resolve_resource_path(path)
    if not resolved.is_file():
        raise FileNotFoundError(f"3D model not found: {resolved}")

    key = str(resolved.resolve())
    cached = _model_registry.get(key)
    if cached is not None:
        return cached

    suffix = resolved.suffix.lower()
    markers: list[GlbMarker] = []
    tris = 0
    bounds = AABB(Vec3(-0.5, -0.5, -0.5), Vec3(0.5, 0.5, 0.5))

    if suffix in (".glb", ".gltf"):
        gltf = _load_gltf_json(resolved)
        markers = parse_glb_markers(resolved)
        min_x = min_y = min_z = math.inf
        max_x = max_y = max_z = -math.inf
        found_bounds = False
        for idx in range(len(gltf.get("meshes", []))):
            mb, mt = _compute_mesh_bounds_from_gltf(gltf, idx)
            tris += mt
            if mb is not None:
                found_bounds = True
                min_x = min(min_x, mb.min_point.x)
                min_y = min(min_y, mb.min_point.y)
                min_z = min(min_z, mb.min_point.z)
                max_x = max(max_x, mb.max_point.x)
                max_y = max(max_y, mb.max_point.y)
                max_z = max(max_z, mb.max_point.z)
        if found_bounds:
            bounds = AABB(Vec3(min_x, min_y, min_z), Vec3(max_x, max_y, max_z))
    elif suffix == ".obj":
        bounds, tris = _parse_obj_stats(resolved)

    model = Model(
        name=resolved.name,
        path=resolved,
        mesh=None,
        bounds=bounds,
        triangle_count=tris,
        markers=markers,
    )
    _model_registry[key] = model
    return model


def load_shader(
    vs_path: str | Path | None = None,
    fs_path: str | Path | None = None,
    *,
    name: str | None = None,
) -> Shader:
    """Load a GLSL vertex and/or fragment shader with hot-reload tracking."""
    vs_res = resolve_resource_path(vs_path) if vs_path is not None else None
    fs_res = resolve_resource_path(fs_path) if fs_path is not None else None

    if vs_res is not None and not vs_res.is_file():
        raise FileNotFoundError(f"Vertex shader not found: {vs_res}")
    if fs_res is not None and not fs_res.is_file():
        raise FileNotFoundError(f"Fragment shader not found: {fs_res}")

    key = f"{vs_res.resolve() if vs_res else ''}|{fs_res.resolve() if fs_res else ''}"
    cached = _shader_registry.get(key)
    if cached is not None:
        return cached

    shader_name = name or (fs_res.name if fs_res else (vs_res.name if vs_res else "shader"))
    shader = Shader(
        name=shader_name,
        vs_path=vs_res,
        fs_path=fs_res,
        vs_source=vs_res.read_text(encoding="utf-8") if vs_res else None,
        fs_source=fs_res.read_text(encoding="utf-8") if fs_res else None,
    )
    _shader_registry[key] = shader
    return shader


def reload_shaders(path: str | Path | None = None) -> dict[str, Any]:
    """Reload one or all registered shaders from disk (used by IPC `reload_shader`)."""
    reloaded: list[str] = []
    errors: list[str] = []
    query = str(path).replace("\\", "/") if path is not None else None

    for shader in _shader_registry.values():
        matches = query is None
        if not matches and query is not None:
            for candidate in (shader.vs_path, shader.fs_path):
                if candidate is None:
                    continue
                c_str = str(candidate).replace("\\", "/")
                if c_str == query or c_str.endswith("/" + query) or candidate.name == Path(query).name:
                    matches = True
                    break
        if not matches:
            continue

        try:
            if shader.vs_path is not None:
                shader.vs_source = shader.vs_path.read_text(encoding="utf-8")
            if shader.fs_path is not None:
                shader.fs_source = shader.fs_path.read_text(encoding="utf-8")
            shader.mark_reload()
            reloaded.append(str(shader.fs_path or shader.vs_path or shader.name))
        except OSError as exc:
            errors.append(str(exc))

    return {
        "ok": len(errors) == 0,
        "reloaded": reloaded,
        "errors": errors,
    }
