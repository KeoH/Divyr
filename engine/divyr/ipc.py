"""Non-blocking TCP JSON-RPC 2.0 debug server matching `protocol/schema.json` v1.2."""

from __future__ import annotations

import json
import os
import selectors
import socket
from typing import TYPE_CHECKING, Any

from .models import reload_shaders
from .process import Signal

if TYPE_CHECKING:
    from .runtime import Runtime

DEFAULT_DEBUG_HOST = "127.0.0.1"
DEFAULT_DEBUG_PORT = 19890
PROTOCOL_VERSION = "1.3"

# JSON-RPC 2.0 & Divyr custom error codes from protocol/schema.json
ERR_PARSE = -32700
ERR_INVALID_REQUEST = -32600
ERR_METHOD_NOT_FOUND = -32601
ERR_INVALID_PARAMS = -32602
ERR_INTERNAL = -32603
ERR_PROCESS_NOT_FOUND = -32001
ERR_INVALID_SIGNAL = -32002
ERR_INVALID_STATE = -32003
ERR_UI_DOCUMENT_NOT_FOUND = -32004
ERR_UI_NODE_NOT_FOUND = -32005


class _ClientConn:
    __slots__ = ("sock", "recv_buf", "send_buf")

    def __init__(self, sock: socket.socket) -> None:
        self.sock = sock
        self.recv_buf = bytearray()
        self.send_buf = bytearray()


class DebugIpcServer:
    """Non-blocking newline-delimited JSON-RPC 2.0 server over TCP localhost."""

    def __init__(
        self,
        runtime: Runtime,
        host: str = DEFAULT_DEBUG_HOST,
        port: int = DEFAULT_DEBUG_PORT,
        engine_version: str = "0.13.0",  # x-release-please-version
    ) -> None:
        self.runtime = runtime
        self.host = host
        self.requested_port = int(port)
        self.port: int = int(port)
        self.engine_version = engine_version

        self._selector = selectors.DefaultSelector()
        self._server_sock: socket.socket | None = None
        self._clients: dict[socket.socket, _ClientConn] = {}
        self._running = False

    def start(self) -> int:
        """Bind and listen on `host:port`. Returns the actual bound port."""
        if self._running:
            return self.port
        srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        srv.bind((self.host, self.requested_port))
        srv.listen(8)
        srv.setblocking(False)
        self.port = int(srv.getsockname()[1])
        self._server_sock = srv
        self._selector.register(srv, selectors.EVENT_READ, data=None)
        self._running = True
        return self.port

    def stop(self) -> None:
        """Close all client connections and the listening socket."""
        if not self._running:
            return
        self._running = False
        for sock in list(self._clients.keys()):
            self._close_client(sock)
        if self._server_sock is not None:
            try:
                self._selector.unregister(self._server_sock)
            except Exception:
                pass
            try:
                self._server_sock.close()
            except Exception:
                pass
            self._server_sock = None
        try:
            self._selector.close()
        except Exception:
            pass

    def _close_client(self, sock: socket.socket) -> None:
        self._clients.pop(sock, None)
        try:
            self._selector.unregister(sock)
        except Exception:
            pass
        try:
            sock.close()
        except Exception:
            pass

    def _accept_clients(self) -> None:
        assert self._server_sock is not None
        while True:
            try:
                conn, _addr = self._server_sock.accept()
            except BlockingIOError:
                break
            except OSError:
                break
            conn.setblocking(False)
            client = _ClientConn(conn)
            self._clients[conn] = client
            self._selector.register(conn, selectors.EVENT_READ, data=client)

    def _flush_client(self, client: _ClientConn) -> None:
        if not client.send_buf:
            return
        try:
            sent = client.sock.send(client.send_buf)
            if sent > 0:
                del client.send_buf[:sent]
        except BlockingIOError:
            pass
        except OSError:
            self._close_client(client.sock)
            return

        if client.sock in self._clients:
            events = selectors.EVENT_READ | (selectors.EVENT_WRITE if client.send_buf else 0)
            try:
                self._selector.modify(client.sock, events, data=client)
            except Exception:
                pass

    def _queue_response(self, client: _ClientConn, payload: dict[str, Any]) -> None:
        line = (json.dumps(payload, separators=(",", ":")) + "\n").encode("utf-8")
        client.send_buf.extend(line)
        self._flush_client(client)

    def poll(self, timeout: float = 0.0) -> None:
        """Poll listening and client sockets without blocking the game loop."""
        if not self._running:
            return
        try:
            events = self._selector.select(timeout=timeout)
        except (OSError, ValueError):
            return

        for key, mask in events:
            if key.data is None:
                self._accept_clients()
                continue

            client: _ClientConn = key.data
            if client.sock not in self._clients:
                continue

            if mask & selectors.EVENT_READ:
                try:
                    chunk = client.sock.recv(65536)
                except BlockingIOError:
                    chunk = None
                except OSError:
                    self._close_client(client.sock)
                    continue

                if chunk == b"":
                    self._close_client(client.sock)
                    continue

                if chunk:
                    client.recv_buf.extend(chunk)
                    self._process_lines(client)

            if (mask & selectors.EVENT_WRITE) and client.sock in self._clients:
                self._flush_client(client)

    def _process_lines(self, client: _ClientConn) -> None:
        while True:
            nl_idx = client.recv_buf.find(b"\n")
            if nl_idx == -1:
                break
            raw_line = bytes(client.recv_buf[:nl_idx]).strip()
            del client.recv_buf[: nl_idx + 1]
            if not raw_line:
                continue
            resp = self.handle_raw_line(raw_line)
            if resp is not None:
                self._queue_response(client, resp)

    @staticmethod
    def _ok(req_id: int | str | None, result: dict[str, Any]) -> dict[str, Any]:
        return {"jsonrpc": "2.0", "id": req_id, "result": result}

    @staticmethod
    def _err(req_id: int | str | None, code: int, message: str, data: Any = None) -> dict[str, Any]:
        err_obj: dict[str, Any] = {"code": code, "message": message}
        if data is not None:
            err_obj["data"] = data
        return {"jsonrpc": "2.0", "id": req_id, "error": err_obj}

    def handle_raw_line(self, raw_line: bytes) -> dict[str, Any]:
        try:
            req = json.loads(raw_line.decode("utf-8"))
        except Exception as exc:
            return self._err(None, ERR_PARSE, "Parse error", str(exc))

        if not isinstance(req, dict):
            return self._err(None, ERR_INVALID_REQUEST, "Invalid Request")

        req_id = req.get("id")
        if req.get("jsonrpc") != "2.0" or not isinstance(req.get("method"), str):
            return self._err(req_id, ERR_INVALID_REQUEST, "Invalid Request")

        if req_id is not None and not isinstance(req_id, (int, str)):
            return self._err(None, ERR_INVALID_REQUEST, "Invalid Request id")

        method: str = req["method"]
        params = req.get("params", {})
        if params is None:
            params = {}
        if not isinstance(params, dict):
            return self._err(req_id, ERR_INVALID_PARAMS, "Params must be a JSON object")

        try:
            return self._dispatch(req_id, method, params)
        except Exception as exc:
            return self._err(req_id, ERR_INTERNAL, "Internal error", str(exc))

    def _dispatch(
        self,
        req_id: int | str | None,
        method: str,
        params: dict[str, Any],
    ) -> dict[str, Any]:
        rt = self.runtime
        sched = rt.scheduler

        if method == "ping":
            return self._ok(
                req_id,
                {
                    "pong": True,
                    "engine_version": self.engine_version,
                    "protocol_version": PROTOCOL_VERSION,
                    "pid": os.getpid(),
                    "mode": getattr(rt, "mode", "2d"),
                    "backend": getattr(rt, "backend_name", "headless"),
                },
            )

        if method == "pause":
            rt.paused = True
            return self._ok(
                req_id,
                {
                    "paused": True,
                    "frame_number": sched.frame_number,
                },
            )

        if method == "resume":
            rt.paused = False
            return self._ok(
                req_id,
                {
                    "paused": False,
                    "frame_number": sched.frame_number,
                },
            )

        if method == "step_frame":
            count = params.get("count", 1)
            if not isinstance(count, int) or isinstance(count, bool) or count < 1:
                return self._err(req_id, ERR_INVALID_PARAMS, "'count' must be an integer >= 1")
            rt.paused = True
            executed = 0
            for _ in range(count):
                rt.step_once()
                executed += 1
            return self._ok(
                req_id,
                {
                    "paused": True,
                    "frame_number": sched.frame_number,
                    "steps_executed": executed,
                },
            )

        if method == "get_process_tree":
            return self._ok(
                req_id,
                {
                    "frame_number": sched.frame_number,
                    "paused": rt.paused,
                    "processes": sched.get_process_tree(),
                },
            )

        if method == "get_process_detail":
            proc_id = params.get("process_id")
            if not isinstance(proc_id, int) or isinstance(proc_id, bool) or proc_id < 1:
                return self._err(req_id, ERR_INVALID_PARAMS, "'process_id' must be an integer >= 1")
            proc = sched.get(proc_id)
            if proc is None:
                return self._err(req_id, ERR_PROCESS_NOT_FOUND, f"Process {proc_id} not found")
            return self._ok(req_id, proc.to_detail_dict())

        if method == "send_signal":
            proc_id = params.get("process_id")
            sig_name = params.get("signal")
            if not isinstance(proc_id, int) or isinstance(proc_id, bool) or proc_id < 1:
                return self._err(req_id, ERR_INVALID_PARAMS, "'process_id' must be an integer >= 1")
            if not isinstance(sig_name, str):
                return self._err(req_id, ERR_INVALID_PARAMS, "'signal' must be a string")
            try:
                sig_enum = Signal(sig_name)
            except ValueError:
                return self._err(req_id, ERR_INVALID_SIGNAL, f"Invalid signal: {sig_name!r}")

            if sched.get(proc_id) is None:
                return self._err(req_id, ERR_PROCESS_NOT_FOUND, f"Process {proc_id} not found")

            affected = sched.signal_ids(proc_id, sig_enum)
            if sig_enum in (Signal.S_KILL, Signal.S_KILL_TREE):
                for pid in affected:
                    rt.ui_manager.unload_for_process(pid)
            return self._ok(
                req_id,
                {
                    "ok": True,
                    "affected_ids": affected,
                },
            )

        if method == "get_telemetry":
            ui_ms = float(getattr(rt, "ui_ms", 0.0))
            if ui_ms <= 0.0:
                ui_ms = float(getattr(rt.ui_manager, "last_ui_ms", 0.0))
            ui_node_count = int(getattr(rt.ui_manager, "node_count", 0))
            return self._ok(
                req_id,
                {
                    "fps": round(float(rt.fps), 2),
                    "frame_time_ms": round(float(rt.frame_time_ms), 3),
                    "logic_ms": round(float(rt.logic_ms), 3),
                    "render_ms": round(float(rt.render_ms), 3),
                    "ui_ms": round(max(0.0, ui_ms), 3),
                    "process_count": sched.process_count,
                    "ui_node_count": max(0, ui_node_count),
                    "paused": rt.paused,
                    "frame_number": sched.frame_number,
                    "draw_calls": max(0, int(rt.renderer.last_draw_calls)),
                    "triangles": max(0, int(rt.renderer.last_triangles)),
                    "physics_ms": round(max(0.0, float(getattr(rt, "physics_ms", 0.0))), 3),
                },
            )

        if method == "get_ui_tree":
            doc_id = params.get("doc_id")
            if doc_id is not None and not isinstance(doc_id, str):
                return self._err(req_id, ERR_INVALID_PARAMS, "'doc_id' must be a string or null")
            if doc_id is not None and not self._has_ui_doc(rt.ui_manager, doc_id):
                return self._err(
                    req_id,
                    ERR_UI_DOCUMENT_NOT_FOUND,
                    f"UI document {doc_id!r} not found",
                )
            tree = rt.ui_manager.get_ipc_tree(doc_id=doc_id)
            documents = tree.get("documents", []) if isinstance(tree, dict) else []
            return self._ok(
                req_id,
                {
                    "frame_number": sched.frame_number,
                    "documents": documents,
                },
            )

        if method == "get_ui_node_detail":
            doc_id = params.get("doc_id")
            node_id = params.get("node_id")
            if not isinstance(doc_id, str) or not doc_id:
                return self._err(req_id, ERR_INVALID_PARAMS, "'doc_id' must be a non-empty string")
            if not isinstance(node_id, str) or not node_id:
                return self._err(req_id, ERR_INVALID_PARAMS, "'node_id' must be a non-empty string")
            if not self._has_ui_doc(rt.ui_manager, doc_id):
                return self._err(
                    req_id,
                    ERR_UI_DOCUMENT_NOT_FOUND,
                    f"UI document {doc_id!r} not found",
                )
            detail = rt.ui_manager.get_ipc_node_detail(doc_id, node_id)
            if detail is None:
                return self._err(
                    req_id,
                    ERR_UI_NODE_NOT_FOUND,
                    f"UI node {node_id!r} not found in document {doc_id!r}",
                )
            return self._ok(req_id, detail)

        if method == "reload_ui":
            path = params.get("path")
            if path is not None and not isinstance(path, str):
                return self._err(req_id, ERR_INVALID_PARAMS, "'path' must be a string or null")
            res = rt.ui_manager.reload_ui(path=path)
            reloaded = list(res.get("reloaded", [])) if isinstance(res, dict) else []
            errors = list(res.get("errors", [])) if isinstance(res, dict) else []
            ok_flag = bool(res.get("ok", len(errors) == 0)) if isinstance(res, dict) else False
            return self._ok(
                req_id,
                {
                    "ok": ok_flag,
                    "reloaded": reloaded,
                    "errors": errors,
                },
            )

        if method == "set_ui_inline_style":
            doc_id = params.get("doc_id")
            node_id = params.get("node_id")
            properties = params.get("properties")
            if not isinstance(doc_id, str) or not doc_id:
                return self._err(req_id, ERR_INVALID_PARAMS, "'doc_id' must be a non-empty string")
            if not isinstance(node_id, str) or not node_id:
                return self._err(req_id, ERR_INVALID_PARAMS, "'node_id' must be a non-empty string")
            if not isinstance(properties, dict) or not all(
                isinstance(k, str) and isinstance(v, str) for k, v in properties.items()
            ):
                return self._err(
                    req_id,
                    ERR_INVALID_PARAMS,
                    "'properties' must be a JSON object mapping string keys to string values",
                )
            if not self._has_ui_doc(rt.ui_manager, doc_id):
                return self._err(
                    req_id,
                    ERR_UI_DOCUMENT_NOT_FOUND,
                    f"UI document {doc_id!r} not found",
                )
            res = rt.ui_manager.set_ipc_inline_style(doc_id, node_id, properties)
            if res is None:
                return self._err(
                    req_id,
                    ERR_UI_NODE_NOT_FOUND,
                    f"UI node {node_id!r} not found in document {doc_id!r}",
                )
            rect = res.get("rect", [0.0, 0.0, 0.0, 0.0]) if isinstance(res, dict) else [0.0, 0.0, 0.0, 0.0]
            return self._ok(req_id, {"ok": True, "rect": rect})

        if method == "highlight_ui_node":
            doc_id = params.get("doc_id")
            node_id = params.get("node_id")
            if doc_id is not None and not isinstance(doc_id, str):
                return self._err(req_id, ERR_INVALID_PARAMS, "'doc_id' must be a string or null")
            if node_id is not None and not isinstance(node_id, str):
                return self._err(req_id, ERR_INVALID_PARAMS, "'node_id' must be a string or null")
            if doc_id is not None and not self._has_ui_doc(rt.ui_manager, doc_id):
                return self._err(
                    req_id,
                    ERR_UI_DOCUMENT_NOT_FOUND,
                    f"UI document {doc_id!r} not found",
                )
            if doc_id is not None and node_id is not None:
                if rt.ui_manager.get_ipc_node_detail(doc_id, node_id) is None:
                    return self._err(
                        req_id,
                        ERR_UI_NODE_NOT_FOUND,
                        f"UI node {node_id!r} not found in document {doc_id!r}",
                    )
            rt.ui_manager.set_highlight_node(doc_id, node_id)
            return self._ok(req_id, {"ok": True})

        # ---- IPC v1.2 / v1.3 3D, VFX & Live Transform Methods ----

        if method == "get_scene_3d":
            payload = rt.scene_3d.to_ipc_dict()
            payload["post_effects"] = rt.vfx.post_process.names()
            payload["lights_2d_count"] = rt.lighting_2d.count
            payload["physics_2d_bodies"] = rt.physics_2d.body_count
            payload["physics_3d_bodies"] = rt.physics_3d.body_count
            return self._ok(req_id, payload)

        if method == "set_debug_draw_3d":
            allowed = ("wireframe", "colliders", "grid", "axes", "raycasts")
            for k, v in params.items():
                if k not in allowed:
                    return self._err(req_id, ERR_INVALID_PARAMS, f"Unknown debug_draw field: {k!r}")
                if not isinstance(v, bool):
                    return self._err(req_id, ERR_INVALID_PARAMS, f"'{k}' must be a boolean")
            rt.scene_3d.debug_draw.update(**params)
            return self._ok(
                req_id,
                {
                    "ok": True,
                    "debug_draw": rt.scene_3d.debug_draw.to_ipc_dict(),
                },
            )

        if method == "reload_shader":
            path = params.get("path")
            if path is not None and not isinstance(path, str):
                return self._err(req_id, ERR_INVALID_PARAMS, "'path' must be a string or null")
            res = reload_shaders(path=path)
            return self._ok(
                req_id,
                {
                    "ok": bool(res["ok"]),
                    "reloaded": list(res["reloaded"]),
                    "errors": list(res["errors"]),
                },
            )

        if method == "set_process_transform":
            from .process3d import Process3D

            proc_id = params.get("process_id")
            if not isinstance(proc_id, int) or isinstance(proc_id, bool) or proc_id < 1:
                return self._err(req_id, ERR_INVALID_PARAMS, "'process_id' must be an integer >= 1")
            proc = sched.get(proc_id)
            if proc is None:
                return self._err(req_id, ERR_PROCESS_NOT_FOUND, f"Process {proc_id} not found")

            allowed_keys = {
                "process_id",
                "x",
                "y",
                "z",
                "rx",
                "ry",
                "rz",
                "scale",
                "scale3d",
                "angle",
                "size",
                "visible",
            }
            for k in params:
                if k not in allowed_keys:
                    return self._err(req_id, ERR_INVALID_PARAMS, f"Unknown transform field: {k!r}")

            if "x" in params:
                proc.x = float(params["x"])
            if "y" in params:
                proc.y = float(params["y"])
            if "z" in params:
                proc.z = float(params["z"]) if isinstance(proc, Process3D) else int(round(float(params["z"])))
            if "angle" in params:
                proc.angle = float(params["angle"])
            if "size" in params:
                proc.size = float(params["size"])
            if "visible" in params:
                if not isinstance(params["visible"], bool):
                    return self._err(req_id, ERR_INVALID_PARAMS, "'visible' must be a boolean")
                proc.visible = params["visible"]

            if isinstance(proc, Process3D):
                if "rx" in params:
                    proc.rx = float(params["rx"])
                if "ry" in params:
                    proc.ry = float(params["ry"])
                if "rz" in params:
                    proc.rz = float(params["rz"])
                if "scale" in params:
                    proc.scale = float(params["scale"])
                if "scale3d" in params:
                    s3 = params["scale3d"]
                    if not isinstance(s3, list) or len(s3) != 3:
                        return self._err(req_id, ERR_INVALID_PARAMS, "'scale3d' must be [sx, sy, sz]")
                    proc.scale = (float(s3[0]), float(s3[1]), float(s3[2]))

            return self._ok(req_id, {"ok": True, "process": proc.to_summary_dict()})

        if method == "set_post_effects":
            effects = params.get("effects")
            if not isinstance(effects, list) or not all(isinstance(e, str) for e in effects):
                return self._err(req_id, ERR_INVALID_PARAMS, "'effects' must be an array of strings")
            active_effects = rt.vfx.post_process.set_effects(effects)
            return self._ok(req_id, {"ok": True, "post_effects": active_effects})

        return self._err(req_id, ERR_METHOD_NOT_FOUND, f"Method not found: {method!r}")

    @staticmethod
    def _has_ui_doc(ui_manager: Any, doc_id: str) -> bool:
        if hasattr(ui_manager, "get_document"):
            return ui_manager.get_document(doc_id) is not None
        if hasattr(ui_manager, "get"):
            return ui_manager.get(doc_id) is not None
        docs = getattr(ui_manager, "documents", None)
        if docs is None:
            docs = getattr(ui_manager, "_documents", None)
        if isinstance(docs, dict):
            return doc_id in docs
        if isinstance(docs, (list, tuple)):
            return any(getattr(d, "doc_id", getattr(d, "id", None)) == doc_id for d in docs)
        tree = ui_manager.get_ipc_tree(doc_id=None)
        if isinstance(tree, dict):
            return any(d.get("doc_id") == doc_id for d in tree.get("documents", []))
        return False
