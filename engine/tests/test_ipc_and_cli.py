"""Tests for TCP JSON-RPC 2.0 debug IPC round-trip, divyr.toml config, and CLI."""

import json
import socket
import threading
import time
from pathlib import Path

import divyr
from divyr import (
    Process,
    Runtime,
    frame,
    load_project_config,
)
from divyr.cli import run_target


def _rpc_call(sock: socket.socket, payload: dict) -> dict:
    raw = (json.dumps(payload) + "\n").encode("utf-8")
    sock.sendall(raw)
    buf = bytearray()
    while b"\n" not in buf:
        chunk = sock.recv(4096)
        assert chunk, "Connection closed before response"
        buf.extend(chunk)
    line = buf.split(b"\n", 1)[0]
    return json.loads(line.decode("utf-8"))


def test_ipc_jsonrpc_roundtrip():
    rt = Runtime(width=160, height=120, fps=60, headless=True, debug_port=0)

    class ChildProc(Process):
        def __init__(self):
            super().__init__(x=12, y=34, z=1)
            self.hp = 5

        def main(self):
            while True:
                self.x += 1
                yield frame(100)

    class RootProc(Process):
        def __init__(self):
            super().__init__(x=10, y=20, z=0)
            self.score = 42

        def main(self):
            self.child = ChildProc()
            while True:
                self.score += 1
                yield frame(100)

    rt.init()
    assert rt.ipc_server is not None
    port = rt.ipc_server.port
    assert port > 0

    root = RootProc()
    rt.scheduler.spawn(root)
    rt.step_once()  # frame 1: spawns child

    # Drive polling on a short background thread while client sends RPCs
    stop_poll = threading.Event()

    def poller():
        while not stop_poll.is_set():
            rt.ipc_server.poll(timeout=0.01)

    t = threading.Thread(target=poller, daemon=True)
    t.start()

    try:
        with socket.create_connection(("127.0.0.1", port), timeout=2.0) as sock:
            # 1. ping
            resp = _rpc_call(sock, {"jsonrpc": "2.0", "id": 1, "method": "ping"})
            assert resp["result"]["pong"] is True
            assert resp["result"]["protocol_version"] == "1.3"
            assert resp["result"]["engine_version"] == divyr.__version__
            assert resp["result"]["mode"] == "2d"
            assert resp["result"]["backend"] == "headless"
            assert isinstance(resp["result"]["pid"], int)

            # 2. pause
            resp = _rpc_call(sock, {"jsonrpc": "2.0", "id": 2, "method": "pause"})
            assert resp["result"]["paused"] is True
            assert resp["result"]["frame_number"] == 1

            # 3. step_frame (count=3)
            resp = _rpc_call(
                sock, {"jsonrpc": "2.0", "id": 3, "method": "step_frame", "params": {"count": 3}}
            )
            assert resp["result"]["paused"] is True
            assert resp["result"]["steps_executed"] == 3
            assert resp["result"]["frame_number"] == 4

            # 4. get_process_tree
            resp = _rpc_call(sock, {"jsonrpc": "2.0", "id": 4, "method": "get_process_tree"})
            tree_res = resp["result"]
            assert tree_res["frame_number"] == 4
            assert tree_res["paused"] is True
            procs = tree_res["processes"]
            assert len(procs) == 2
            root_summary = next(p for p in procs if p["type"] == "RootProc")
            child_summary = next(p for p in procs if p["type"] == "ChildProc")
            assert child_summary["father_id"] == root_summary["id"]
            assert root_summary["state"] == "ALIVE"

            # 5. get_process_detail
            resp = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 5,
                    "method": "get_process_detail",
                    "params": {"process_id": root_summary["id"]},
                },
            )
            detail = resp["result"]
            assert detail["frame_percent"] == 100.0
            assert child_summary["id"] in detail["children_ids"]
            assert detail["locals"]["score"] >= 45

            # 6. get_telemetry
            resp = _rpc_call(sock, {"jsonrpc": "2.0", "id": 6, "method": "get_telemetry"})
            tel = resp["result"]
            for field in (
                "fps",
                "frame_time_ms",
                "logic_ms",
                "render_ms",
                "ui_ms",
                "process_count",
                "ui_node_count",
                "paused",
                "frame_number",
                "draw_calls",
                "triangles",
                "physics_ms",
            ):
                assert field in tel
            assert tel["process_count"] == 2

            # 6b. get_scene_3d & set_debug_draw_3d & reload_shader (IPC v1.2)
            resp = _rpc_call(sock, {"jsonrpc": "2.0", "id": 61, "method": "get_scene_3d"})
            s3d = resp["result"]
            assert s3d["active_camera"] is None
            assert s3d["lights"] == []
            assert s3d["debug_draw"]["wireframe"] is False

            resp = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 62,
                    "method": "set_debug_draw_3d",
                    "params": {"wireframe": True, "colliders": True, "grid": True},
                },
            )
            assert resp["result"]["ok"] is True
            assert resp["result"]["debug_draw"]["wireframe"] is True
            assert resp["result"]["debug_draw"]["colliders"] is True
            assert resp["result"]["debug_draw"]["grid"] is True

            resp = _rpc_call(sock, {"jsonrpc": "2.0", "id": 63, "method": "reload_shader"})
            assert resp["result"]["ok"] is True
            assert isinstance(resp["result"]["reloaded"], list)

            # 7. send_signal (S_FREEZE -> S_WAKEUP -> S_KILL_TREE)
            resp = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 7,
                    "method": "send_signal",
                    "params": {"process_id": child_summary["id"], "signal": "S_FREEZE"},
                },
            )
            assert resp["result"]["ok"] is True
            assert resp["result"]["affected_ids"] == [child_summary["id"]]

            resp = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 8,
                    "method": "send_signal",
                    "params": {"process_id": root_summary["id"], "signal": "S_KILL_TREE"},
                },
            )
            assert resp["result"]["ok"] is True
            assert set(resp["result"]["affected_ids"]) == {root_summary["id"], child_summary["id"]}

            # 8. Error codes: process not found (-32001), invalid signal (-32002), method not found (-32601)
            resp = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 9,
                    "method": "get_process_detail",
                    "params": {"process_id": 9999},
                },
            )
            assert resp["error"]["code"] == -32001

            resp = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 10,
                    "method": "send_signal",
                    "params": {"process_id": 1, "signal": "S_NOPE"},
                },
            )
            assert resp["error"]["code"] == -32002

            resp = _rpc_call(sock, {"jsonrpc": "2.0", "id": 11, "method": "no_such_method"})
            assert resp["error"]["code"] == -32601

            # 9. resume
            resp = _rpc_call(sock, {"jsonrpc": "2.0", "id": 12, "method": "resume"})
            assert resp["result"]["paused"] is False
    finally:
        stop_poll.set()
        t.join(timeout=1.0)
        rt.ipc_server.stop()


def test_project_config_and_cli_run(tmp_path: Path):
    (tmp_path / "divyr.toml").write_text(
        '[project]\nname = "mini_game"\nresolution = [160, 120]\nfps = 60\nentry_point = "main.py"\nscale = 2\ndependencies = ["sqlalchemy>=2.0", "requests"]\n',
        encoding="utf-8",
    )
    marker = tmp_path / "ran.txt"
    (tmp_path / "main.py").write_text(
        f"""
import divyr

class Ticker(divyr.Process):
    def main(self):
        ticks = 0
        while True:
            ticks += 1
            if ticks == 5:
                open({str(marker)!r}, "w").write("ok")
            yield divyr.frame()

divyr.run(Ticker)
""",
        encoding="utf-8",
    )

    cfg = load_project_config(tmp_path)
    assert cfg.name == "mini_game"
    assert cfg.resolution == (160, 120)
    assert cfg.dependencies == ["sqlalchemy>=2.0", "requests"]

    rc = run_target(tmp_path, headless=True, max_frames=10)
    assert rc == 0
    assert marker.read_text() == "ok"
