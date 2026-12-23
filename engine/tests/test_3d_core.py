"""Tests for 3D math, Process3D, Camera3D, Light3D, FogConfig, GLB marker parsing, CollisionSystem3D, and IPC v1.2."""

from __future__ import annotations

import json
import math
import struct
from pathlib import Path

import divyr
from divyr import (
    AABB,
    BoxCollider,
    Camera3D,
    CapsuleCollider,
    FogConfig,
    Light3D,
    Process3D,
    Ray,
    Runtime,
    SphereCollider,
    Vec3,
    add_light,
    add_static_collider,
    collision_3d,
    create_cube_model,
    create_plane_mesh,
    create_sphere_mesh,
    frame,
    get_camera_3d,
    ground_height_below,
    load_model,
    load_shader,
    parse_glb_markers,
    raycast,
    reload_shaders,
    set_camera_3d,
    set_fog,
    spawn_from_glb,
)


def _write_minimal_glb(path: Path) -> None:
    """Build a valid binary GLB file containing a floor mesh collider + named spawn empties."""
    # Simple 2x2 flat quad at y=0 (2 triangles, 4 vertices)
    positions = [
        -4.0, 0.0, -4.0,
         4.0, 0.0, -4.0,
         4.0, 0.0,  4.0,
        -4.0, 0.0,  4.0,
    ]
    indices = [0, 1, 2, 0, 2, 3]
    pos_bytes = struct.pack("<12f", *positions)
    idx_bytes = struct.pack("<6H", *indices)
    bin_blob = pos_bytes + idx_bytes
    while len(bin_blob) % 4 != 0:
        bin_blob += b"\x00"

    gltf = {
        "asset": {"version": "2.0", "generator": "divyr-test"},
        "scene": 0,
        "scenes": [{"nodes": [0, 1, 2, 3]}],
        "nodes": [
            {
                "name": "collider_floor",
                "mesh": 0,
                "translation": [0.0, 0.0, 0.0],
            },
            {
                "name": "spawn_player",
                "translation": [1.5, 2.0, -3.0],
                "extras": {"hp": 100},
            },
            {
                "name": "spawn_enemy_01",
                "translation": [-2.0, 1.0, 2.5],
                "scale": [1.0, 1.0, 1.0],
            },
            {
                "name": "collider_wall",
                "translation": [5.0, 1.0, 0.0],
                "scale": [1.0, 2.0, 6.0],
            },
        ],
        "meshes": [
            {
                "name": "FloorMesh",
                "primitives": [
                    {
                        "attributes": {"POSITION": 0},
                        "indices": 1,
                    }
                ],
            }
        ],
        "buffers": [{"byteLength": len(bin_blob)}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": len(pos_bytes)},
            {"buffer": 0, "byteOffset": len(pos_bytes), "byteLength": len(idx_bytes)},
        ],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": 5126,
                "count": 4,
                "type": "VEC3",
                "min": [-4.0, 0.0, -4.0],
                "max": [4.0, 0.0, 4.0],
            },
            {
                "bufferView": 1,
                "componentType": 5123,
                "count": 6,
                "type": "SCALAR",
            },
        ],
    }

    json_bytes = json.dumps(gltf, separators=(",", ":")).encode("utf-8")
    while len(json_bytes) % 4 != 0:
        json_bytes += b" "

    total_len = 12 + 8 + len(json_bytes) + 8 + len(bin_blob)
    header = struct.pack("<4sII", b"glTF", 2, total_len)
    json_chunk = struct.pack("<II", len(json_bytes), 0x4E4F534A) + json_bytes
    bin_chunk = struct.pack("<II", len(bin_blob), 0x004E4942) + bin_blob
    path.write_bytes(header + json_chunk + bin_chunk)


def test_math3d_vectors_aabb_and_ray():
    a = Vec3(1.0, 2.0, 3.0)
    b = Vec3(4.0, -2.0, 1.0)
    assert (a + b) == Vec3(5.0, 0.0, 4.0)
    assert math.isclose(Vec3.right().cross(Vec3.up()).z, 1.0, abs_tol=1e-6)
    assert math.isclose(Vec3(3.0, 4.0, 0.0).length(), 5.0, abs_tol=1e-6)

    box = AABB.from_center_size(Vec3(0.0, 0.0, -5.0), Vec3(2.0, 2.0, 2.0))
    ray = Ray(Vec3(0.0, 0.0, 0.0), Vec3(0.0, 0.0, -1.0))
    hit = ray.intersects_aabb(box)
    assert hit is not None
    dist, normal = hit
    assert math.isclose(dist, 4.0, abs_tol=1e-5)
    assert normal == Vec3(0.0, 0.0, 1.0)

    sph = ray.intersects_sphere(Vec3(0.0, 0.0, -10.0), 2.0)
    assert sph is not None
    assert math.isclose(sph[0], 8.0, abs_tol=1e-5)


def test_process3d_movement_and_ipc_v12_serialization():
    cube = create_cube_model(1.0, 2.0, 1.0, name="hero_cube")
    p = Process3D(
        x=1.0,
        y=2.5,
        z=-4.25,
        yaw=90.0,
        scale=(1.0, 2.0, 1.0),
        model=cube,
        collider=BoxCollider(size=(1.0, 1.0, 1.0)),
    )
    assert p.yaw == 90.0
    assert p.z == -4.25

    # yaw=+90 turns left toward -X in right-handed Y-up (-Z forward)
    p.advance_3d(2.0)
    assert math.isclose(p.x, -1.0, abs_tol=1e-5)
    assert math.isclose(p.z, -4.25, abs_tol=1e-5)

    summary = p.to_summary_dict()
    assert summary["space"] == "3d"
    assert summary["z"] == -4.25
    assert summary["rot"] == [0.0, 90.0, 0.0]
    assert summary["scale3d"] == [1.0, 2.0, 1.0]
    assert summary["model"] == "hero_cube"
    assert summary["billboard"] is None
    assert summary["visible"] is True

    detail = p.to_detail_dict()
    assert "rx" not in detail["locals"]
    assert "model" not in detail["locals"]


def test_camera3d_follow_orbit_fps_and_scene3d():
    target = Process3D(x=10.0, y=2.0, z=-5.0)
    cam = Camera3D(position=(0.0, 4.0, 10.0), target=(0.0, 0.0, 0.0), fov=60.0)
    cam.follow(target, offset=(0.0, 3.0, 8.0), look_offset=(0.0, 1.0, 0.0), smoothing=1.0)
    assert cam.position == Vec3(10.0, 5.0, 3.0)
    assert cam.target == Vec3(10.0, 3.0, -5.0)

    cam.orbit(Vec3(0.0, 0.0, 0.0), yaw_deg=0.0, pitch_deg=0.0, distance=5.0)
    assert math.isclose(cam.position.z, 5.0, abs_tol=1e-5)

    cam.fps_look(Vec3(0.0, 1.7, 0.0), yaw_deg=0.0, pitch_deg=0.0)
    assert math.isclose(cam.target.z, -1.0, abs_tol=1e-5)

    rt = Runtime(width=320, height=180, headless=True, mode="3d")
    prev_rt = divyr.runtime._active_runtime
    divyr.runtime._active_runtime = rt
    try:
        set_camera_3d(cam)
        assert get_camera_3d() is cam
        add_light(Light3D(kind="directional", direction=(-1.0, -1.0, 0.0), intensity=1.2, name="sun"))
        set_fog(FogConfig(enabled=True, color=(15, 20, 30), start=10.0, end=50.0))
        ipc_scene = rt.scene_3d.to_ipc_dict()
        assert ipc_scene["active_camera"]["fov"] == 60.0
        assert len(ipc_scene["lights"]) == 1
        assert ipc_scene["lights"][0]["name"] == "sun"
        assert ipc_scene["fog"]["enabled"] is True
    finally:
        divyr.runtime._active_runtime = prev_rt


def test_glb_markers_spawn_and_collision3d_raycast(tmp_path: Path):
    glb_path = tmp_path / "arena.glb"
    _write_minimal_glb(glb_path)

    markers = parse_glb_markers(glb_path)
    names = [m.name for m in markers]
    assert "collider_floor" in names
    assert "spawn_player" in names
    assert "spawn_enemy_01" in names
    assert "collider_wall" in names

    floor_m = next(m for m in markers if m.name == "collider_floor")
    assert floor_m.has_mesh is True
    assert floor_m.mesh_bounds is not None
    assert floor_m.mesh_bounds.min_point.x == -4.0
    assert floor_m.mesh_bounds.max_point.x == 4.0

    mdl = load_model(glb_path)
    assert mdl.triangle_count == 2
    assert len(mdl.markers) == 4

    spawned_log: list[tuple[str, tuple[float, float, float]]] = []
    hits_log: list[str] = []

    class Enemy3D(Process3D):
        def __init__(self, x: float, y: float, z: float) -> None:
            super().__init__(
                x=x,
                y=y,
                z=z,
                mesh=create_sphere_mesh(0.5),
                collider=SphereCollider(radius=0.6),
            )

        def main(self):
            while True:
                yield frame()

    class Hero3D(Process3D):
        def __init__(self, x: float, y: float, z: float) -> None:
            super().__init__(
                x=x,
                y=y,
                z=z,
                mesh=create_plane_mesh(1.0, 1.0),
                collider=CapsuleCollider(radius=0.5, height=1.8),
            )

        def main(self):
            # Check ground below from y=2.0 -> floor at y=0.0
            gy = ground_height_below(self.x, self.y, self.z, ignore=self)
            assert gy is not None and math.isclose(gy, 0.0, abs_tol=1e-4)

            # Raycast towards static wall at x=5.0 (width=1.0 -> min_x=4.5)
            wall_hit = raycast(Vec3(0.0, 1.0, 0.0), Vec3(1.0, 0.0, 0.0), max_distance=20.0, ignore=self)
            assert wall_hit is not None
            assert wall_hit.static_collider is not None
            assert wall_hit.static_collider.name == "collider_wall"
            assert math.isclose(wall_hit.distance, 4.5, abs_tol=1e-4)

            # Move onto enemy to test Process3D collision_3d
            self.x, self.y, self.z = -2.0, 1.0, 2.5
            hit = collision_3d(Enemy3D)
            if hit is not None:
                hits_log.append(type(hit).__name__)
            while True:
                yield frame()

    def setup():
        set_camera_3d(Camera3D(position=(0, 6, 10), target=(0, 0, 0)))
        spawn_from_glb(
            glb_path,
            mapping={
                "spawn_player": lambda m: (spawned_log.append((m.name, m.position)), Hero3D(m.x, m.y, m.z))[1],
                "spawn_enemy_": lambda m: (spawned_log.append((m.name, m.position)), Enemy3D(m.x, m.y, m.z))[1],
            },
        )
        # Also verify explicit static collider API
        add_static_collider(AABB(Vec3(-10, -2, -10), Vec3(10, -1, 10)), name="subfloor")

    rt = divyr.run(setup, width=320, height=180, headless=True, mode="3d", max_frames=3)
    assert len(spawned_log) == 2
    assert hits_log == ["Enemy3D"]
    assert rt.renderer.last_draw_calls >= 2
    assert rt.renderer.last_triangles > 0


def test_shader_load_and_hot_reload(tmp_path: Path):
    fs = tmp_path / "custom.fs"
    fs.write_text("#version 330\nvoid main(){}\n", encoding="utf-8")
    shd = load_shader(fs_path=fs)
    shd.set_uniform("uTime", 1.5)
    assert shd.uniforms["uTime"] == 1.5
    assert "void main" in (shd.fs_source or "")

    fs.write_text("#version 330\n// updated\nvoid main(){}\n", encoding="utf-8")
    res = reload_shaders(str(fs))
    assert res["ok"] is True
    assert len(res["reloaded"]) == 1
    assert "// updated" in (shd.fs_source or "")
    assert shd._needs_reload is True
