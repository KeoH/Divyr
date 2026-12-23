"""Tests for declarative `*.scene.json` loader (`load_scene_3d`) and IPC v1.3 (`set_process_transform`, `set_post_effects`)."""

from __future__ import annotations

import json
import math
import socket
import threading
from pathlib import Path

import divyr
from divyr import (
    Process,
    Process3D,
    Runtime,
    Surface,
    add_light_2d,
    create_fpg,
    frame,
    load_scene_3d,
)


def _rpc_call(sock: socket.socket, payload: dict) -> dict:
    raw = (json.dumps(payload) + "\n").encode("utf-8")
    sock.sendall(raw)
    buf = bytearray()
    while b"\n" not in buf:
        chunk = sock.recv(4096)
        assert chunk, "Connection closed before response"
        buf.extend(chunk)
    return json.loads(buf.split(b"\n", 1)[0].decode("utf-8"))


def test_load_scene_3d_roundtrip_with_registry_and_colliders(tmp_path: Path):
    fpg = create_fpg("scene_sprites")
    fpg.add_surface(1, Surface((16, 16), (255, 220, 80, 255)), alias="hero")

    scene_data = {
        "version": "1.0",
        "mode": "2.5d",
        "camera": {
            "position": [0.0, 4.0, 12.0],
            "target": [0.0, 1.0, 0.0],
            "up": [0.0, 1.0, 0.0],
            "fov": 50.0,
            "projection": "perspective",
            "near": 0.1,
            "far": 200.0,
        },
        "skybox": {
            "top_color": [12, 24, 48],
            "bottom_color": [64, 120, 200],
            "enabled": True,
        },
        "fog": {
            "enabled": True,
            "color": [20, 30, 50],
            "start": 12.0,
            "end": 65.0,
            "density": 0.02,
        },
        "post_effects": ["vignette", "bloom"],
        "lights": [
            {
                "name": "sun",
                "kind": "directional",
                "position": [5.0, 12.0, 5.0],
                "direction": [-0.3, -1.0, -0.2],
                "color": [255, 245, 220],
                "intensity": 1.15,
                "cast_shadows": True,
            }
        ],
        "entities": [
            {
                "name": "floor_collider",
                "kind": "collider",
                "position": [0.0, -0.5, 0.0],
                "scale": [20.0, 1.0, 4.0],
                "collider": {"kind": "box", "size": [20.0, 1.0, 4.0]},
            },
            {
                "name": "pillar",
                "kind": "model",
                "model": "mesh:cube",
                "position": [3.0, 1.0, -2.0],
                "rotation": [0.0, 45.0, 0.0],
                "scale": [1.0, 2.0, 1.0],
                "color": [180, 190, 210],
            },
            {
                "name": "hero_actor",
                "kind": "billboard",
                "process_class": "CustomHero",
                "fpg": "scene_sprites",
                "graph": "hero",
                "sprite_mode": "quad_upright",
                "blob_shadow": True,
                "position": [1.0, 1.5, 0.0],
                "rotation": [0.0, 0.0, 0.0],
                "scale": [1.0, 1.0, 1.0],
                "extras": {"hp": 5},
            },
        ],
    }

    scene_file = tmp_path / "level1.scene.json"
    scene_file.write_text(json.dumps(scene_data), encoding="utf-8")

    custom_spawned: list[dict] = []

    class CustomHero(Process3D):
        def __init__(self, ent: dict) -> None:
            super().__init__(
                fpg=fpg,
                graph=ent.get("graph", "hero"),
                sprite_mode=ent.get("sprite_mode", "quad_upright"),
                blob_shadow=bool(ent.get("blob_shadow", True)),
            )
            self.hp = int(ent.get("extras", {}).get("hp", 3))
            custom_spawned.append(ent)

        def main(self):
            while True:
                yield frame()

    loaded_ref = []

    def setup():
        loaded = load_scene_3d(scene_file, registry={"CustomHero": CustomHero})
        loaded_ref.append(loaded)

    rt = divyr.run(setup, width=320, height=180, headless=True, mode="2.5d", max_frames=2)
    loaded = loaded_ref[0]

    assert loaded.mode == "2.5d"
    assert loaded.camera is not None and loaded.camera.fov == 50.0
    assert rt.scene_3d.active_camera is loaded.camera
    assert rt.scene_3d.skybox is not None and rt.scene_3d.skybox.top_color == (12, 24, 48)
    assert rt.scene_3d.fog is not None and rt.scene_3d.fog.end == 65.0
    assert rt.vfx.post_process.names() == ["vignette", "bloom"]
    assert len(rt.scene_3d.lights) == 1 and rt.scene_3d.lights[0].cast_shadows is True
    assert len(rt.collision_system_3d.static_colliders) == 1
    assert rt.collision_system_3d.static_colliders[0].name == "floor_collider"
    assert len(custom_spawned) == 1
    hero = loaded.spawned_by_name["hero_actor"]
    assert isinstance(hero, CustomHero)
    assert hero.hp == 5
    assert math.isclose(hero.x, 1.0) and math.isclose(hero.y, 1.5)
    assert "pillar" in loaded.spawned_by_name


def test_ipc_v13_live_transform_and_post_effects():
    rt = Runtime(width=320, height=180, fps=60, headless=True, debug_port=0, mode="3d")

    class Hero3D(Process3D):
        def __init__(self) -> None:
            super().__init__(x=1.0, y=2.0, z=-3.0, ry=15.0)

        def main(self):
            while True:
                yield frame()

    class Hud2D(Process):
        def __init__(self) -> None:
            super().__init__(x=10.0, y=20.0, z=-50, angle=0.0, size=100.0)

        def main(self):
            while True:
                yield frame()

    prev_rt = divyr.runtime._active_runtime
    prev_sched = divyr.set_active_scheduler(rt.scheduler)
    divyr.runtime._active_runtime = rt
    rt.init()
    assert rt.ipc_server is not None
    port = rt.ipc_server.port

    hero = Hero3D()
    hud = Hud2D()
    add_light_2d(50, 50, radius=80)
    rt.step_once()

    stop_poll = threading.Event()

    def poller():
        while not stop_poll.is_set():
            rt.ipc_server.poll(timeout=0.01)

    t = threading.Thread(target=poller, daemon=True)
    t.start()

    try:
        with socket.create_connection(("127.0.0.1", port), timeout=2.0) as sock:
            # 1. ping v1.3
            resp = _rpc_call(sock, {"jsonrpc": "2.0", "id": 1, "method": "ping"})
            assert resp["result"]["protocol_version"] == "1.3"
            assert resp["result"]["engine_version"] == divyr.__version__

            # 2. set_post_effects
            resp = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "set_post_effects",
                    "params": {"effects": ["vignette", "crt"]},
                },
            )
            assert resp["result"]["ok"] is True
            assert resp["result"]["post_effects"] == ["vignette", "crt"]

            # 3. get_scene_3d reports v1.3 fields
            resp = _rpc_call(sock, {"jsonrpc": "2.0", "id": 3, "method": "get_scene_3d"})
            s3d = resp["result"]
            assert s3d["post_effects"] == ["vignette", "crt"]
            assert s3d["lights_2d_count"] == 1
            assert s3d["physics_2d_bodies"] == 0
            assert s3d["physics_3d_bodies"] == 0

            # 4. set_process_transform on Process3D
            resp = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "set_process_transform",
                    "params": {
                        "process_id": hero.id,
                        "x": 5.5,
                        "y": 3.25,
                        "z": -8.0,
                        "rx": 10.0,
                        "ry": 90.0,
                        "rz": 5.0,
                        "scale3d": [2.0, 2.5, 3.0],
                        "visible": False,
                    },
                },
            )
            assert resp["result"]["ok"] is True
            p_res = resp["result"]["process"]
            assert p_res["x"] == 5.5 and p_res["y"] == 3.25 and p_res["z"] == -8.0
            assert p_res["rot"] == [10.0, 90.0, 5.0]
            assert p_res["scale3d"] == [2.0, 2.5, 3.0]
            assert p_res["visible"] is False
            assert hero.x == 5.5 and hero.ry == 90.0 and hero.visible is False

            # 5. set_process_transform on 2D Process
            resp = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 5,
                    "method": "set_process_transform",
                    "params": {
                        "process_id": hud.id,
                        "x": 42.0,
                        "angle": 45.0,
                        "size": 150.0,
                        "visible": False,
                    },
                },
            )
            assert resp["result"]["ok"] is True
            assert hud.x == 42.0 and hud.angle == 45.0 and hud.size == 150.0 and hud.visible is False

            # 6. Unknown process_id -> -32001
            resp = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 6,
                    "method": "set_process_transform",
                    "params": {"process_id": 99999, "x": 1.0},
                },
            )
            assert resp["error"]["code"] == -32001
    finally:
        stop_poll.set()
        t.join(timeout=1.0)
        rt.ipc_server.stop()
        divyr.runtime._active_runtime = prev_rt
        divyr.set_active_scheduler(prev_sched)
