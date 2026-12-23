"""Comprehensive headless test suite for Divyr's declarative UI Toolkit (.dui + .dcss)."""

from __future__ import annotations

import json
import math
import socket
import threading
from dataclasses import dataclass
from pathlib import Path

import divyr
import pytest
from divyr import (
    Rect,
    Surface,
    S_FREEZE,
    S_KILL,
    S_KILL_TREE,
    S_SLEEP,
    S_WAKEUP,
    Process,
    Runtime,
    UIEvent,
    UIProcess,
    create_fpg,
    frame,
    key_pressed,
    load_fpg,
    load_ui,
    mouse_pressed,
    resolve_fpg,
    signal,
    ui_wants_keyboard,
    ui_wants_mouse,
    unload_ui,
)
from divyr.ui import UIParseError


def _rpc_call(sock: socket.socket, payload: dict) -> dict:
    raw = (json.dumps(payload) + "\n").encode("utf-8")
    sock.sendall(raw)
    buf = bytearray()
    while b"\n" not in buf:
        chunk = sock.recv(8192)
        assert chunk, "IPC connection closed before response"
        buf.extend(chunk)
    line = buf.split(b"\n", 1)[0]
    return json.loads(line.decode("utf-8"))


def _write_ui_files(tmp_path: Path, dui: str, dcss: str | None = None) -> Path:
    ui_dir = tmp_path / "assets" / "ui"
    ui_dir.mkdir(parents=True, exist_ok=True)
    if dcss is not None:
        (ui_dir / "style.dcss").write_text(dcss, encoding="utf-8")
    dui_path = ui_dir / "main.dui"
    dui_path.write_text(dui, encoding="utf-8")
    return dui_path


# ---------------------------------------------------------------------------
# 1. Parsing, CSS Variables, Selectors, Specificity & Diagnostics
# ---------------------------------------------------------------------------


def test_parse_dui_dcss_variables_selectors_and_errors(tmp_path: Path):
    dcss = """
    :root {
      --primary: #6366f1;
      --pad: 8px;
    }
    ui {
      width: 100%;
      height: 100%;
      font-size: 14px;
    }
    .panel {
      background-color: #112233;
      padding: var(--pad);
    }
    .panel > button.primary {
      background-color: var(--primary);
      color: #ffffff;
    }
    .panel button {
      background-color: #333333;
    }
    #special-btn {
      background-color: rgb(10, 200, 30);
    }
    #hp::fill {
      background-color: rgba(34, 197, 94, 1.0);
    }
    """
    dui = """
    <ui>
      <link rel="stylesheet" href="style.dcss" />
      <box id="root-panel" class="panel">
        <button id="btn-a" class="primary">Play</button>
        <button id="special-btn" class="primary">Special</button>
        <progress id="hp" value="50" max="100" />
      </box>
    </ui>
    """
    dui_path = _write_ui_files(tmp_path, dui, dcss)

    rt = Runtime(width=320, height=240, headless=True)
    rt.init()
    doc = rt.ui_manager.load(dui_path)
    rt.step_once()

    btn_a = doc.query("#btn-a")
    btn_special = doc.query("#special-btn")
    hp = doc.query("#hp")
    assert btn_a is not None and btn_special is not None and hp is not None

    # Specificity: `.panel > button.primary` (0,2,1) beats `.panel button` (0,1,1)
    assert btn_a.computed_style.background_color == (99, 102, 241, 255)
    # ID selector `#special-btn` (1,0,0) beats class+tag selectors
    assert btn_special.computed_style.background_color == (10, 200, 30, 255)
    # Antialias defaults to True per AGENTS.md
    assert btn_a.computed_style.antialias is True
    # Query combinators
    assert len(doc.query_all(".panel > button")) == 2
    assert len(doc.query_all("ui button.primary")) == 2

    # Invalid XML raises UIParseError with line/col metadata
    broken = tmp_path / "assets" / "ui" / "broken.dui"
    broken.write_text("<ui>\n  <box>\n</ui>\n", encoding="utf-8")
    with pytest.raises(UIParseError) as exc_info:
        rt.ui_manager.load(broken)
    assert exc_info.value.line is not None and exc_info.value.line >= 2


# ---------------------------------------------------------------------------
# 2. Responsive Flexbox & Absolute Layout at BOTH 320x240 AND 1280x720
# ---------------------------------------------------------------------------


@pytest.mark.parametrize("res", [(320, 240), (1280, 720)])
def test_flexbox_and_absolute_layout_multi_resolution(tmp_path: Path, res: tuple[int, int]):
    w, h = res
    dcss = """
    ui {
      width: 100%;
      height: 100%;
    }
    #top-bar {
      position: absolute;
      top: 10px;
      left: 5vw;
      right: 5vw;
      height: 10vh;
      display: flex;
      flex-direction: row;
      justify-content: space-between;
      align-items: center;
      padding: 0 10px;
      gap: 8px;
    }
    #left-box {
      width: 20%;
      height: 50%;
    }
    #grow-box {
      flex-grow: 1;
      height: 50%;
    }
    #right-box {
      width: 40px;
      height: 50%;
    }
    #centered-modal {
      position: absolute;
      left: 50%;
      top: 50%;
      width: 50vw;
      height: 50vh;
      margin-left: -25vw;
      margin-top: -25vh;
    }
    """
    dui = """
    <ui>
      <link rel="stylesheet" href="style.dcss" />
      <box id="top-bar">
        <box id="left-box" />
        <box id="grow-box" />
        <box id="right-box" />
      </box>
      <box id="centered-modal" />
    </ui>
    """
    dui_path = _write_ui_files(tmp_path, dui, dcss)
    rt = Runtime(width=w, height=h, headless=True)
    rt.init()
    doc = rt.ui_manager.load(dui_path)
    rt.step_once()

    top_bar = doc.query("#top-bar")
    left_box = doc.query("#left-box")
    grow_box = doc.query("#grow-box")
    right_box = doc.query("#right-box")
    modal = doc.query("#centered-modal")
    assert top_bar and left_box and grow_box and right_box and modal

    bx, by, bw, bh = top_bar.computed_rect
    assert math.isclose(bx, w * 0.05, abs_tol=1.5)
    assert math.isclose(by, 10.0, abs_tol=1.0)
    assert math.isclose(bw, w * 0.90, abs_tol=1.5)
    assert math.isclose(bh, h * 0.10, abs_tol=1.5)

    # Row order & flex-grow fills remaining width inside content box (bw - 20 padding)
    lx, ly, lw, lh = left_box.computed_rect
    gx, _gy, gw, _gh = grow_box.computed_rect
    rx, _ry, rw, _rh = right_box.computed_rect
    assert lx < gx < rx
    assert math.isclose(rw, 40.0, abs_tol=1.0)
    assert gw > 0.0
    assert math.isclose(lw + gw + rw + 16.0, bw - 20.0, abs_tol=2.0)
    # align-items: center vertically centers children inside top-bar
    assert math.isclose(ly + lh / 2.0, by + bh / 2.0, abs_tol=1.5)

    # Modal centered with % + vw/vh + negative margin
    mx, my, mw, mh = modal.computed_rect
    assert math.isclose(mw, w * 0.5, abs_tol=1.5)
    assert math.isclose(mh, h * 0.5, abs_tol=1.5)
    assert math.isclose(mx, w * 0.25, abs_tol=1.5)
    assert math.isclose(my, h * 0.25, abs_tol=1.5)


# ---------------------------------------------------------------------------
# 3. FPG resolve_fpg(name_or_path) + 9-Slice Rendering
# ---------------------------------------------------------------------------


def test_fpg_resolve_by_name_and_nine_slice_rendering(tmp_path: Path):
    dfpg_dir = tmp_path / "assets" / "ui_pack.dfpg"
    dfpg_dir.mkdir(parents=True)

    # 12x12 texture: bright red 4px corners, blue 4px center
    tex = Surface((12, 12), (0, 0, 255, 255))
    for cx, cy in ((0, 0), (8, 0), (0, 8), (8, 8)):
        tex.fill((255, 0, 0, 255), Rect(cx, cy, 4, 4))
    tex.save(dfpg_dir / "panel.png")

    atlas = {
        "version": "1.0",
        "name": "hud_atlas",
        "graphs": [
            {
                "id": 1,
                "alias": "frame_9s",
                "image": "panel.png",
                "nine_slice": [4, 4, 4, 4],
            }
        ],
    }
    (dfpg_dir / "atlas.json").write_text(json.dumps(atlas), encoding="utf-8")

    fpg = load_fpg(dfpg_dir)
    assert fpg["frame_9s"].nine_slice == [4, 4, 4, 4]
    # resolve_fpg supports name, stem, filename, full path, and int ID
    assert resolve_fpg("hud_atlas") is fpg
    assert resolve_fpg("ui_pack") is fpg
    assert resolve_fpg("ui_pack.dfpg") is fpg
    assert resolve_fpg(dfpg_dir) is fpg
    assert resolve_fpg(fpg.id) is fpg

    dcss = """
    ui { width: 100%; height: 100%; }
    #panel {
      position: absolute;
      left: 10px;
      top: 10px;
      width: 80px;
      height: 60px;
      background-image: fpg("ui_pack", "frame_9s");
    }
    """
    dui = '<ui><link rel="stylesheet" href="style.dcss" /><box id="panel" /></ui>'
    dui_path = _write_ui_files(tmp_path, dui, dcss)

    rt = Runtime(width=120, height=100, headless=True, clear_color=(0, 0, 0))
    rt.init()
    rt.ui_manager.load(dui_path)
    rt.step_once()

    canvas = rt.renderer.canvas
    assert canvas is not None
    # Top-left and bottom-right corners of 80x60 panel at (10,10) must remain crisp red
    assert canvas.get_at((11, 11))[:3] == (255, 0, 0)
    assert canvas.get_at((88, 68))[:3] == (255, 0, 0)
    # Center of stretched 80x60 panel must be blue
    assert canvas.get_at((50, 40))[:3] == (0, 0, 255)


# ---------------------------------------------------------------------------
# 4. 3-Tier Dirty-Flag Caching (Clean Blit + Hover Skips Layout)
# ---------------------------------------------------------------------------


def test_dirty_flag_caching_skips_layout_on_hover_and_clean_frames(tmp_path: Path):
    dcss = """
    ui { width: 100%; height: 100%; pointer-events: none; }
    #btn {
      position: absolute;
      left: 20px;
      top: 20px;
      width: 100px;
      height: 30px;
      background-color: #203040;
      color: #ffffff;
      pointer-events: auto;
    }
    #btn:hover {
      background-color: #406080;
    }
    """
    dui = '<ui><link rel="stylesheet" href="style.dcss" /><button id="btn">Hover Me</button></ui>'
    dui_path = _write_ui_files(tmp_path, dui, dcss)

    rt = Runtime(width=320, height=240, headless=True)
    rt.init()
    rt.ui_manager.load(dui_path)
    ui_renderer = rt.ui_manager.renderer

    # Frame 1: initial paint
    rt.step_once()
    layout_after_f1 = ui_renderer.layout_passes
    paint_after_f1 = ui_renderer.paint_passes
    assert layout_after_f1 >= 1
    assert paint_after_f1 == 1

    # Frame 2 (no changes): ZERO layout and ZERO paint passes (pure cached surface blit!)
    rt.step_once()
    assert ui_renderer.layout_passes == layout_after_f1
    assert ui_renderer.paint_passes == paint_after_f1

    # Frame 3: Hover over button (only background-color changes -> MUST repaint, MUST NOT re-layout!)
    rt.input.inject_mouse(50, 35)
    rt.step_once()
    assert ui_renderer.paint_passes == paint_after_f1 + 1
    assert ui_renderer.layout_passes == layout_after_f1


# ---------------------------------------------------------------------------
# 5. Z-Order Interleaving (Backdrop UI < Sprite < HUD UI < TextManager < Modal UI)
# ---------------------------------------------------------------------------


def test_z_order_interleaving_with_sprites_and_text(tmp_path: Path):
    fpg = create_fpg("z_test")
    green = Surface((40, 40), (0, 255, 0, 255))
    fpg.add_surface(1, green)

    rt = Runtime(width=100, height=100, headless=True, clear_color=(0, 0, 0))
    rt.init()

    class StaticSprite(Process):
        def main(self):
            while True:
                yield frame()

    # Sprite at z=0 centered at (50, 50) -> covers [30..70, 30..70]
    sprite_proc = StaticSprite(x=50, y=50, z=0, fpg=fpg, graph=1)
    rt.scheduler.spawn(sprite_proc)

    # 1. Backdrop UI at z=50 (behind sprite z=0) -> red
    rt.ui_manager.load_string(
        '<ui><box style="position:absolute; left:30px; top:30px; width:40px; height:40px; background-color:#ff0000;" /></ui>',
        z=50,
    )
    rt.step_once()
    assert rt.renderer.canvas is not None
    assert rt.renderer.canvas.get_at((50, 50))[:3] == (0, 255, 0)

    # 2. HUD UI at z=-500 (in front of sprite z=0) -> blue
    rt.ui_manager.load_string(
        '<ui><box style="position:absolute; left:30px; top:30px; width:40px; height:40px; background-color:#0000ff;" /></ui>',
        z=-500,
    )
    rt.step_once()
    assert rt.renderer.canvas.get_at((50, 50))[:3] == (0, 0, 255)

    # 3. Modal UI at z=-1500 (in front of TextManager z=-1000) -> yellow
    rt.text_manager.write(45, 45, "X", color=(255, 255, 255), size=20, z=-1000)
    rt.ui_manager.load_string(
        '<ui><box style="position:absolute; left:30px; top:30px; width:40px; height:40px; background-color:#ffff00;" /></ui>',
        z=-1500,
    )
    rt.step_once()
    assert rt.renderer.canvas.get_at((50, 50))[:3] == (255, 255, 0)


# ---------------------------------------------------------------------------
# 6. Input Hit-Testing, Consumption, stop_propagation, Focus & Keyboard Nav
# ---------------------------------------------------------------------------


def test_input_hit_testing_consumption_focus_and_keyboard_nav(tmp_path: Path):
    dcss = """
    ui { width: 100%; height: 100%; pointer-events: none; }
    #bar {
      position: absolute;
      left: 10px;
      top: 10px;
      display: flex;
      flex-direction: row;
      gap: 10px;
      pointer-events: auto;
    }
    button {
      width: 60px;
      height: 24px;
      background-color: #222222;
      pointer-events: auto;
    }
    """
    dui = """
    <ui>
      <link rel="stylesheet" href="style.dcss" />
      <box id="bar">
        <button id="btn-1" tabindex="0">One</button>
        <button id="btn-2" tabindex="1">Two</button>
      </box>
    </ui>
    """
    dui_path = _write_ui_files(tmp_path, dui, dcss)

    log: list[str] = []

    class Tester(Process):
        def main(self):
            doc = load_ui(dui_path)
            assert doc is not None
            self.doc = doc

            parent_bar = doc.query("#bar")
            btn1 = doc.query("#btn-1")
            btn2 = doc.query("#btn-2")
            assert parent_bar and btn1 and btn2

            parent_bar.on("click", lambda ev: log.append("bar-click"))

            def on_btn1(ev: UIEvent):
                log.append("btn1-click")
                ev.stop_propagation()

            btn1.on("click", on_btn1)
            btn2.on("click", lambda ev: log.append("btn2-click"))

            while True:
                if mouse_pressed()[0]:
                    log.append("game-click")
                if mouse_pressed(ignore_ui=True)[0]:
                    log.append("raw-click")
                if doc.clicked("#btn-1"):
                    log.append("polled-btn1")
                if doc.clicked("#btn-2"):
                    log.append("polled-btn2")
                if key_pressed("enter"):
                    log.append("game-enter")
                if key_pressed("enter", ignore_ui=True):
                    log.append("raw-enter")
                yield frame()

    rt = Runtime(width=320, height=240, headless=True)

    # Run inside Runtime.run context manually via helper
    prev_rt = divyr.runtime._active_runtime
    prev_sched = divyr.set_active_scheduler(rt.scheduler)
    divyr.runtime._active_runtime = rt
    try:
        rt.init()
        proc = Tester()
        rt.step_once()  # frame 1: mounts UI

        # 1. Click outside UI (pointer-events: none area) -> NOT consumed, game receives click
        rt.input.inject_mouse(250, 200, buttons=(True, False, False), pressed=(True, False, False))
        rt.step_once()
        assert ui_wants_mouse() is False
        assert "game-click" in log
        log.clear()

        # 2. Press + release on btn-1 (at x=10..70, y=10..34) -> consumed by UI, stop_propagation blocks bar-click
        rt.input.inject_mouse(30, 20, buttons=(True, False, False), pressed=(True, False, False))
        rt.step_once()
        assert ui_wants_mouse() is True
        assert "game-click" not in log
        assert "raw-click" in log
        log.clear()

        rt.input.inject_mouse(30, 20, buttons=(False, False, False), released={0})
        rt.step_once()
        assert "btn1-click" in log
        assert "polled-btn1" in log
        assert "bar-click" not in log  # blocked by stop_propagation()
        assert proc.doc.focused_node is proc.doc.query("#btn-1")
        log.clear()

        # 3. Keyboard Tab moves focus to btn-2 and consumes keyboard
        rt.input.set_key_state("tab", True)
        rt.step_once()
        rt.input.set_key_state("tab", False)
        assert ui_wants_keyboard() is True
        assert proc.doc.focused_node is proc.doc.query("#btn-2")

        # 4. Pressing Enter activates focused btn-2 (bubbles to bar-click!) and gates game-enter
        rt.input.set_key_state("enter", True)
        rt.step_once()
        rt.input.set_key_state("enter", False)
        assert "btn2-click" in log
        assert "bar-click" in log
        assert "polled-btn2" in log
        assert "game-enter" not in log
        assert "raw-enter" in log

        # 5. inject_text delivers text_input across step_once
        rt.input.inject_text("hero")
        rt.step_once()
        assert rt.input.text_input == "hero"

        assert unload_ui(proc.doc) is True
    finally:
        divyr.runtime._active_runtime = prev_rt
        divyr.set_active_scheduler(prev_sched)


# ---------------------------------------------------------------------------
# 7. UIProcess Lifecycle & DIV Signals (S_SLEEP, S_FREEZE, S_WAKEUP, S_KILL)
# ---------------------------------------------------------------------------


def test_uiprocess_signals_and_reactive_binding(tmp_path: Path):
    dcss = """
    ui { width: 100%; height: 100%; pointer-events: none; }
    #btn { position: absolute; left: 10px; top: 10px; width: 80px; height: 24px; pointer-events: auto; }
    #hp { position: absolute; left: 10px; top: 40px; width: 100px; height: 10px; }
    #hp::fill { background-color: #22c55e; }
    """
    dui = """
    <ui>
      <link rel="stylesheet" href="style.dcss" />
      <button id="btn">SCORE {{ score:06d }}</button>
      <progress id="hp" value="{{ hp }}" max="{{ max_hp }}" />
    </ui>
    """
    dui_path = _write_ui_files(tmp_path, dui, dcss)

    @dataclass
    class State:
        score: int = 7
        hp: int = 50
        max_hp: int = 100

    state = State()
    clicks: list[int] = []

    class HudProc(UIProcess):
        def main(self):
            self.load_ui(dui_path, z=-500)
            assert self.ui is not None
            self.ui.bind(state)
            btn = self.ui.query("#btn")
            assert btn is not None
            btn.on("click", lambda _ev: clicks.append(state.score))
            while True:
                yield frame()

    rt = Runtime(width=320, height=240, headless=True)
    prev_rt = divyr.runtime._active_runtime
    prev_sched = divyr.set_active_scheduler(rt.scheduler)
    divyr.runtime._active_runtime = rt
    try:
        rt.init()
        hud = HudProc()
        rt.step_once()

        assert hud.ui is not None
        assert hud.ui.query("#btn").text == "SCORE 000007"
        assert hud.ui.query("#hp").value == 50.0
        assert len(rt.ui_manager.get_draw_items((320, 240))) == 1

        # Reactive bind updates on mutation; unchanged values do not trigger repaint
        paint_before = rt.ui_manager.renderer.paint_passes
        rt.step_once()
        assert rt.ui_manager.renderer.paint_passes == paint_before

        state.score = 42
        state.hp = 25
        rt.step_once()
        assert hud.ui.query("#btn").text == "SCORE 000042"
        assert hud.ui.query("#hp").value == 25.0
        assert rt.ui_manager.renderer.paint_passes == paint_before + 1

        # S_SLEEP: hidden from draw items AND input ignored
        signal(hud, S_SLEEP)
        assert len(rt.ui_manager.get_draw_items((320, 240))) == 0
        rt.input.inject_mouse(20, 20, pressed=(True, False, False), released={0})
        rt.step_once()
        assert clicks == []

        # S_FREEZE: rendered in draw items, but input disabled
        signal(hud, S_WAKEUP)
        signal(hud, S_FREEZE)
        assert len(rt.ui_manager.get_draw_items((320, 240))) == 1
        rt.input.inject_mouse(20, 20, pressed=(True, False, False), released={0})
        rt.step_once()
        assert clicks == []

        # S_WAKEUP: rendered AND interactive again
        signal(hud, S_WAKEUP)
        rt.input.inject_mouse(20, 20, pressed=(True, False, False), released={0})
        rt.step_once()
        assert clicks == [42]

        # S_KILL: auto-unloads UI document cleanly
        signal(hud, S_KILL)
        assert len(rt.ui_manager.documents) == 0

        # Non-UIProcess owner cleanup on S_KILL_TREE
        class PlainOwner(Process):
            def main(self):
                while True:
                    yield frame()

        plain = PlainOwner()
        load_ui(dui_path, owner_pid=plain.id)
        assert len(rt.ui_manager.documents) == 1
        signal(plain, S_KILL_TREE)
        rt.step_once()
        assert len(rt.ui_manager.documents) == 0
    finally:
        divyr.runtime._active_runtime = prev_rt
        divyr.set_active_scheduler(prev_sched)


# ---------------------------------------------------------------------------
# 8. IPC v1.1 JSON-RPC 2.0 Round-Trip (Matching protocol/schema.json)
# ---------------------------------------------------------------------------


def test_ipc_v1_1_ui_methods_and_hot_reload(tmp_path: Path):
    dcss = """
    ui { width: 100%; height: 100%; }
    #card {
      position: absolute;
      left: 10px;
      top: 12px;
      width: 120px;
      height: 50px;
      padding: 4px 6px;
      margin: 2px;
      border: 1px solid #6366f1;
      background-color: #131722;
    }
    """
    dui = """
    <ui>
      <link rel="stylesheet" href="style.dcss" />
      <box id="card" class="panel">
        <label id="title">HELLO {{ name }}</label>
      </box>
    </ui>
    """
    dui_path = _write_ui_files(tmp_path, dui, dcss)
    dcss_path = dui_path.parent / "style.dcss"

    rt = Runtime(width=320, height=240, fps=60, headless=True, debug_port=0)
    rt.init()
    assert rt.ipc_server is not None
    port = rt.ipc_server.port

    doc = rt.ui_manager.load(dui_path, z=-500)
    doc.bind({"name": "DIVYR"})
    rt.step_once()

    stop_poll = threading.Event()

    def poller():
        while not stop_poll.is_set():
            rt.ipc_server.poll(timeout=0.01)

    t = threading.Thread(target=poller, daemon=True)
    t.start()

    try:
        with socket.create_connection(("127.0.0.1", port), timeout=2.0) as sock:
            # 1. get_telemetry includes ui_ms & ui_node_count
            tel = _rpc_call(sock, {"jsonrpc": "2.0", "id": 1, "method": "get_telemetry"})["result"]
            assert isinstance(tel["ui_ms"], (int, float)) and tel["ui_ms"] >= 0.0
            assert isinstance(tel["ui_node_count"], int) and tel["ui_node_count"] >= 3

            # 2. get_ui_tree (all documents)
            tree_resp = _rpc_call(sock, {"jsonrpc": "2.0", "id": 2, "method": "get_ui_tree"})["result"]
            assert tree_resp["frame_number"] == 1
            assert len(tree_resp["documents"]) == 1
            doc_summary = tree_resp["documents"][0]
            doc_id = doc_summary["doc_id"]
            assert doc_summary["z"] == -500
            assert doc_summary["visible"] is True
            root_node = doc_summary["root"]
            assert root_node["tag"] == "ui"
            card_node = root_node["children"][0]
            assert card_node["id"] == "card"
            assert card_node["classes"] == ["panel"]
            assert len(card_node["rect"]) == 4
            card_nid = card_node["node_id"]
            title_nid = card_node["children"][0]["node_id"]

            # 3. get_ui_node_detail
            detail = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "get_ui_node_detail",
                    "params": {"doc_id": doc_id, "node_id": title_nid},
                },
            )["result"]
            assert detail["doc_id"] == doc_id
            assert detail["node_id"] == title_nid
            assert detail["text"] == "HELLO DIVYR"
            assert "content" in detail["box_model"]
            assert "padding" in detail["box_model"]
            assert "border" in detail["box_model"]
            assert "margin" in detail["box_model"]
            assert isinstance(detail["computed_style"], dict)
            assert isinstance(detail["bindings"], dict)

            # 4. set_ui_inline_style (resize card + remove property via empty string)
            edit_res = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "set_ui_inline_style",
                    "params": {
                        "doc_id": doc_id,
                        "node_id": card_nid,
                        "properties": {"width": "200px", "height": "80px"},
                    },
                },
            )["result"]
            assert edit_res["ok"] is True
            assert math.isclose(edit_res["rect"][2], 200.0, abs_tol=1.0)
            assert math.isclose(edit_res["rect"][3], 80.0, abs_tol=1.0)

            edit_clear = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 5,
                    "method": "set_ui_inline_style",
                    "params": {
                        "doc_id": doc_id,
                        "node_id": card_nid,
                        "properties": {"width": ""},
                    },
                },
            )["result"]
            assert math.isclose(edit_clear["rect"][2], 120.0, abs_tol=1.0)

            # 5. highlight_ui_node (set + clear)
            hl_on = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 6,
                    "method": "highlight_ui_node",
                    "params": {"doc_id": doc_id, "node_id": card_nid},
                },
            )["result"]
            assert hl_on == {"ok": True}
            rt.step_once()  # draws highlight overlay without error

            hl_off = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 7,
                    "method": "highlight_ui_node",
                    "params": {"doc_id": None, "node_id": None},
                },
            )["result"]
            assert hl_off == {"ok": True}

            # 6. reload_ui hot-reload (modify .dcss on disk, reload by .dcss path, preserves bindings!)
            dcss_path.write_text(dcss.replace("width: 120px;", "width: 180px;"), encoding="utf-8")
            rel_res = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 8,
                    "method": "reload_ui",
                    "params": {"path": str(dcss_path)},
                },
            )["result"]
            assert rel_res["ok"] is True
            assert len(rel_res["reloaded"]) == 1
            assert rel_res["errors"] == []

            tree_after = _rpc_call(
                sock,
                {"jsonrpc": "2.0", "id": 9, "method": "get_ui_tree", "params": {"doc_id": doc_id}},
            )["result"]
            new_card = tree_after["documents"][0]["root"]["children"][0]
            assert math.isclose(new_card["rect"][2], 180.0, abs_tol=1.0)

            # 7. Error codes -32004 (UI_DOCUMENT_NOT_FOUND) and -32005 (UI_NODE_NOT_FOUND)
            err_doc = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 10,
                    "method": "get_ui_tree",
                    "params": {"doc_id": "no_such_doc"},
                },
            )["error"]
            assert err_doc["code"] == -32004

            err_detail_doc = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 11,
                    "method": "get_ui_node_detail",
                    "params": {"doc_id": "no_such_doc", "node_id": "n0"},
                },
            )["error"]
            assert err_detail_doc["code"] == -32004

            err_node = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 12,
                    "method": "get_ui_node_detail",
                    "params": {"doc_id": doc_id, "node_id": "no_such_node"},
                },
            )["error"]
            assert err_node["code"] == -32005

            err_style_node = _rpc_call(
                sock,
                {
                    "jsonrpc": "2.0",
                    "id": 13,
                    "method": "set_ui_inline_style",
                    "params": {"doc_id": doc_id, "node_id": "no_such_node", "properties": {"width": "10px"}},
                },
            )["error"]
            assert err_style_node["code"] == -32005
    finally:
        stop_poll.set()
        t.join(timeout=1.0)
        rt.ipc_server.stop()


# ---------------------------------------------------------------------------
# 9. Phase 3: <input type="text"> Widget, Caret, Maxlength, Submit & Binding
# ---------------------------------------------------------------------------


def test_input_widget_editing_caret_maxlength_submit_and_binding(tmp_path: Path):
    dcss = """
    ui { width: 100%; height: 100%; pointer-events: none; }
    #name-in {
      position: absolute;
      left: 10px;
      top: 10px;
      width: 140px;
      height: 24px;
      background-color: #1c2233;
      color: #ffffff;
      pointer-events: auto;
    }
    """
    dui = """
    <ui>
      <link rel="stylesheet" href="style.dcss" />
      <input id="name-in" type="text" placeholder="Name..." maxlength="8" value="{{ name }}" />
    </ui>
    """
    dui_path = _write_ui_files(tmp_path, dui, dcss)

    @dataclass
    class State:
        name: str = "Hero"

    state = State()
    changes: list[str] = []
    submits: list[str] = []

    rt = Runtime(width=320, height=240, headless=True)
    rt.init()
    doc = rt.ui_manager.load(dui_path)
    doc.bind(state)
    inp = doc.query("#name-in")
    assert inp is not None
    inp.on("change", lambda ev: changes.append(str(ev.value)))
    inp.on("submit", lambda ev: submits.append(str(ev.value)))

    rt.step_once()
    assert doc.value("#name-in") == "Hero"
    assert rt.ui_manager.wants_text_input() is False
    assert rt.renderer._text_input_active is False

    # Click input to focus -> wants_text_input() & renderer text-input flag turn ON
    rt.input.inject_mouse(40, 20, buttons=(True, False, False), pressed=(True, False, False))
    rt.step_once()
    rt.input.inject_mouse(40, 20, buttons=(False, False, False), released={0})
    rt.step_once()
    assert doc.focused_node is inp
    assert rt.ui_manager.wants_text_input() is True
    assert rt.renderer._text_input_active is True

    # Live typing is NOT clobbered by unchanged bound state across frames
    rt.input.inject_text("!")
    rt.step_once()
    assert doc.value("#name-in") == "Hero!"
    assert changes[-1] == "Hero!"
    rt.step_once()
    assert doc.value("#name-in") == "Hero!"

    # Caret Left x2, insert "X", then Backspace, Home, Delete, End
    rt.input.set_key_state("left", True)
    rt.step_once()
    rt.input.set_key_state("left", False)
    rt.input.set_key_state("left", True)
    rt.step_once()
    rt.input.set_key_state("left", False)
    rt.input.inject_text("X")
    rt.step_once()
    assert doc.value("#name-in") == "HerXo!"

    rt.input.set_key_state("backspace", True)
    rt.step_once()
    rt.input.set_key_state("backspace", False)
    assert doc.value("#name-in") == "Hero!"

    rt.input.set_key_state("home", True)
    rt.step_once()
    rt.input.set_key_state("home", False)
    rt.input.set_key_state("delete", True)
    rt.step_once()
    rt.input.set_key_state("delete", False)
    assert doc.value("#name-in") == "ero!"

    # End + maxlength="8" clamping
    rt.input.set_key_state("end", True)
    rt.step_once()
    rt.input.set_key_state("end", False)
    rt.input.inject_text("123456789")
    rt.step_once()
    assert len(str(doc.value("#name-in"))) == 8
    assert doc.value("#name-in") == "ero!1234"

    # Enter fires submit
    rt.input.set_key_state("enter", True)
    rt.step_once()
    rt.input.set_key_state("enter", False)
    assert submits == ["ero!1234"]

    # Escape blurs input -> wants_text_input turns OFF, binding resumes on next change
    rt.input.set_key_state("escape", True)
    rt.step_once()
    rt.input.set_key_state("escape", False)
    assert doc.focused_node is None
    assert rt.ui_manager.wants_text_input() is False
    assert rt.renderer._text_input_active is False

    state.name = "Pilot"
    rt.step_once()
    assert doc.value("#name-in") == "Pilot"


# ---------------------------------------------------------------------------
# 10. Phase 3: <slider> Scrubbing, Keyboard/Gamepad Stepping & Binding
# ---------------------------------------------------------------------------


def test_slider_widget_drag_keyboard_step_and_binding(tmp_path: Path):
    dcss = """
    ui { width: 100%; height: 100%; pointer-events: none; }
    #vol {
      position: absolute;
      left: 20px;
      top: 20px;
      width: 100px;
      height: 16px;
      background-color: #1e293b;
      pointer-events: auto;
    }
    #vol::fill { background-color: #6366f1; }
    #vol::thumb { width: 10px; height: 16px; background-color: #f8fafc; }
    """
    dui = """
    <ui>
      <link rel="stylesheet" href="style.dcss" />
      <slider id="vol" min="0" max="100" step="10" value="{{ volume }}" />
    </ui>
    """
    dui_path = _write_ui_files(tmp_path, dui, dcss)

    @dataclass
    class AudioState:
        volume: float = 50.0

    state = AudioState()
    seen: list[float] = []

    rt = Runtime(width=320, height=240, headless=True)
    rt.init()
    doc = rt.ui_manager.load(dui_path)
    doc.bind(state)
    slider = doc.query("#vol")
    assert slider is not None
    slider.on("change", lambda ev: seen.append(float(ev.value)))
    rt.step_once()
    assert doc.value("#vol") == 50.0

    # Click at x=90 on track [20..120] -> 70% -> snapped to 70.0
    rt.input.inject_mouse(90, 28, buttons=(True, False, False), pressed=(True, False, False))
    rt.step_once()
    assert doc.value("#vol") == 70.0
    assert seen[-1] == 70.0

    # Drag outside horizontal bounds while holding mouse -> pointer captured, clamps to 100.0
    rt.input.inject_mouse(200, 60, buttons=(True, False, False), pressed=(False, False, False))
    rt.step_once()
    assert doc.value("#vol") == 100.0

    # Release drag
    rt.input.inject_mouse(200, 60, buttons=(False, False, False), released={0})
    rt.step_once()

    # Focused Left arrow & gamepad "left" step down by 10
    assert doc.focused_node is slider
    rt.input.set_key_state("left", True)
    rt.step_once()
    rt.input.set_key_state("left", False)
    assert doc.value("#vol") == 90.0

    rt.input.inject_gamepad("left")
    rt.step_once()
    assert doc.value("#vol") == 80.0

    # Reactive binding update when unfocused
    doc.focus(None)
    state.volume = 20.0
    rt.step_once()
    assert doc.value("#vol") == 20.0


# ---------------------------------------------------------------------------
# 11. Phase 3: <scroll> Mouse Wheel, Clamping, Clipping & Scrolled Hit-Testing
# ---------------------------------------------------------------------------


def test_scroll_widget_wheel_clamp_clip_and_scrolled_hit_test(tmp_path: Path):
    dcss = """
    ui { width: 100%; height: 100%; pointer-events: none; }
    #list {
      position: absolute;
      left: 10px;
      top: 10px;
      width: 120px;
      height: 60px;
      display: flex;
      flex-direction: column;
      background-color: #131722;
      pointer-events: auto;
    }
    .row-btn {
      width: 100px;
      height: 30px;
      background-color: #334155;
      pointer-events: auto;
    }
    """
    dui = """
    <ui>
      <link rel="stylesheet" href="style.dcss" />
      <scroll id="list">
        <button id="item-0" class="row-btn">Zero</button>
        <button id="item-1" class="row-btn">One</button>
        <button id="item-2" class="row-btn">Two</button>
        <button id="item-3" class="row-btn">Three</button>
        <button id="item-4" class="row-btn">Four</button>
      </scroll>
    </ui>
    """
    dui_path = _write_ui_files(tmp_path, dui, dcss)

    clicked: list[str] = []
    rt = Runtime(width=320, height=240, headless=True)
    rt.init()
    doc = rt.ui_manager.load(dui_path)
    scroll_el = doc.query("#list")
    item4 = doc.query("#item-4")
    assert scroll_el is not None and item4 is not None
    item4.on("click", lambda _ev: clicked.append("item-4"))

    rt.step_once()
    assert scroll_el.scroll_content_h >= 150.0
    assert math.isclose(scroll_el.max_scroll_y, 90.0, abs_tol=1.0)
    assert scroll_el.scroll_y == 0.0

    # Before scrolling, clicking bottom of scroll viewport (y=55) hits item-1, NOT item-4
    rt.input.inject_mouse(50, 55, pressed=(True, False, False), released={0})
    rt.step_once()
    assert clicked == []

    # Mouse wheel scroll down (negative wheel y scrolls content down)
    rt.input.inject_mouse(50, 40, wheel=(0.0, -5.0))
    rt.step_once()
    assert scroll_el.scroll_y > 0.0
    assert scroll_el.scroll_y <= scroll_el.max_scroll_y

    # Clamp test via scroll_to
    scroll_el.scroll_to(9999.0)
    assert math.isclose(scroll_el.scroll_y, scroll_el.max_scroll_y, abs_tol=0.5)
    scroll_el.scroll_to(-50.0)
    assert scroll_el.scroll_y == 0.0

    # Scroll to bottom -> item-4 (at content y=120..150) is now at viewport y=40..70!
    scroll_el.scroll_to(90.0)
    rt.step_once()
    rt.input.inject_mouse(50, 55, pressed=(True, False, False), released={0})
    rt.step_once()
    assert clicked == ["item-4"]


# ---------------------------------------------------------------------------
# 12. Phase 3: Spatial Focus Navigation (Keyboard, Gamepad & nav-* Overrides)
# ---------------------------------------------------------------------------


def test_spatial_focus_navigation_keyboard_gamepad_and_overrides(tmp_path: Path):
    dcss = """
    ui { width: 100%; height: 100%; pointer-events: none; }
    button { position: absolute; width: 60px; height: 24px; pointer-events: auto; }
    #tl { left: 20px; top: 20px; }
    #tr { left: 120px; top: 20px; }
    #bl { left: 20px; top: 80px; }
    #br { left: 120px; top: 80px; }
    """
    dui = """
    <ui>
      <link rel="stylesheet" href="style.dcss" />
      <button id="tl" tabindex="0" nav-right="#br">TL</button>
      <button id="tr" tabindex="1">TR</button>
      <button id="bl" tabindex="2">BL</button>
      <button id="br" tabindex="3">BR</button>
    </ui>
    """
    dui_path = _write_ui_files(tmp_path, dui, dcss)

    activated: list[str] = []
    rt = Runtime(width=320, height=240, headless=True)
    rt.init()
    doc = rt.ui_manager.load(dui_path)
    for bid in ("tl", "tr", "bl", "br"):
        el = doc.query(f"#{bid}")
        assert el is not None
        el.on("click", lambda _ev, name=bid: activated.append(name))

    rt.step_once()
    doc.focus(doc.query("#tl"))

    # Spatial gamepad navigation: TL -> down -> BL -> right -> BR -> up -> TR -> left -> TL
    for action, expected_id in (
        ("down", "bl"),
        ("right", "br"),
        ("up", "tr"),
        ("left", "tl"),
    ):
        rt.input.inject_gamepad(action)
        rt.step_once()
        assert doc.focused_node is not None
        assert doc.focused_node.id == expected_id

    # Explicit nav-right="#br" override on #tl jumps diagonally to #br
    rt.input.set_key_state("right", True)
    rt.step_once()
    rt.input.set_key_state("right", False)
    assert doc.focused_node is not None and doc.focused_node.id == "br"

    # Gamepad confirm triggers click on focused #br
    rt.input.inject_gamepad("confirm")
    rt.step_once()
    assert activated == ["br"]

    # Canonical joyhat & joybutton events map cleanly to gamepad_pressed
    hat_ev = {"type": "joyhat", "joy": 0, "hat": 0, "value": (0, -1)}
    btn_ev = {"type": "joybutton", "joy": 0, "button": 0}
    rt.input.begin_frame([hat_ev, btn_ev], (320, 240), (320, 240))
    assert "down" in rt.input.gamepad_pressed
    assert "confirm" in rt.input.gamepad_pressed


# ---------------------------------------------------------------------------
# 13. Phase 3: CSS Transitions Interpolation & Clean Idle Stop
# ---------------------------------------------------------------------------


def test_css_transition_interpolation_and_idle_clean_stop(tmp_path: Path):
    dcss = """
    ui { width: 100%; height: 100%; pointer-events: none; }
    #box {
      position: absolute;
      left: 10px;
      top: 10px;
      width: 100px;
      height: 30px;
      background-color: #000000;
      opacity: 0.2;
      transition: background-color 200ms linear, opacity 200ms linear, width 200ms linear;
      pointer-events: auto;
    }
    #box:hover {
      background-color: #ffffff;
      opacity: 1.0;
      width: 200px;
    }
    """
    dui = '<ui><link rel="stylesheet" href="style.dcss" /><box id="box" /></ui>'
    dui_path = _write_ui_files(tmp_path, dui, dcss)

    rt = Runtime(width=320, height=240, fps=60, headless=True)
    rt.init()
    doc = rt.ui_manager.load(dui_path)
    box = doc.query("#box")
    assert box is not None

    # Initial settled frame
    rt.step_once()
    assert box.computed_style.background_color == (0, 0, 0, 255)
    assert math.isclose(box.computed_rect[2], 100.0, abs_tol=1.0)

    # Hover for 6 frames (~100ms of a 200ms linear transition -> ~50% progress)
    for _ in range(6):
        rt.input.inject_mouse(50, 25)
        rt.step_once()

    mid_r = box.computed_style.background_color[0]
    mid_op = box.computed_style.opacity
    mid_w = box.computed_rect[2]
    assert 40 < mid_r < 220
    assert 0.35 < mid_op < 0.90
    assert 115.0 < mid_w < 185.0

    # Continue hovering for 12 more frames (>200ms) -> settled at target
    for _ in range(12):
        rt.input.inject_mouse(50, 25)
        rt.step_once()

    assert box.computed_style.background_color == (255, 255, 255, 255)
    assert math.isclose(box.computed_style.opacity, 1.0, abs_tol=0.02)
    assert math.isclose(box.computed_rect[2], 200.0, abs_tol=1.0)

    # Next idle frame while settled: ZERO layout & ZERO paint churn!
    layout_before = rt.ui_manager.renderer.layout_passes
    paint_before = rt.ui_manager.renderer.paint_passes
    rt.input.inject_mouse(50, 25)
    rt.step_once()
    assert rt.ui_manager.renderer.layout_passes == layout_before
    assert rt.ui_manager.renderer.paint_passes == paint_before


# ---------------------------------------------------------------------------
# 14. Phase 3: Dual Coordinate Space ("window") & Additive IPC Fields
# ---------------------------------------------------------------------------


def test_window_coordinate_space_and_ipc_phase3_fields(tmp_path: Path):
    dcss = """
    ui { width: 100%; height: 100%; pointer-events: none; }
    #win-btn {
      position: absolute;
      right: 10px;
      top: 10px;
      width: 100px;
      height: 30px;
      background-color: #22c55e;
      pointer-events: auto;
    }
    """
    dui = """
    <ui>
      <link rel="stylesheet" href="style.dcss" />
      <button id="win-btn">HD Button</button>
    </ui>
    """
    dui_path = _write_ui_files(tmp_path, dui, dcss)

    # 1. Headless fallback renders coordinate_space="window" onto logical canvas
    rt = Runtime(width=320, height=240, scale=2, headless=True, clear_color=(0, 0, 0))
    prev_rt = divyr.runtime._active_runtime
    prev_sched = divyr.set_active_scheduler(rt.scheduler)
    divyr.runtime._active_runtime = rt
    try:
        rt.init()
        win_doc = load_ui(dui_path, z=-2000, coordinate_space="window")
        assert win_doc is not None
        assert win_doc.coordinate_space == "window"
        rt.step_once()
        assert rt.renderer.canvas is not None
        # At logical 320x240, right:10px width:100px -> x=[210..310], y=[10..40]
        assert rt.renderer.canvas.get_at((215, 14))[:3] == (34, 197, 94)

        # 2. Native 2x window rendering (640x480) + native window mouse hit-testing!
        win_surf = Surface((640, 480), (0, 0, 0, 255))
        rt.renderer.window = win_surf
        rt.renderer.headless = False
        clicks: list[str] = []
        btn = win_doc.query("#win-btn")
        assert btn is not None
        btn.on("click", lambda _ev: clicks.append("hd"))

        rt.step_once()
        # At native 640x480, right:10px width:100px -> x=[530..630], y=[10..40]
        assert win_surf.get_at((535, 14))[:3] == (34, 197, 94)

        # Click at native window coordinates (580, 25) -> hits #win-btn
        rt.input.inject_mouse(
            290, 12.5, pressed=(True, False, False), released={0}, window_pos=(580, 25)
        )
        rt.step_once()
        assert clicks == ["hd"]

        # 3. Verify additive IPC fields (`coordinate_space`, `value`, `scroll_offset`)
        tree = rt.ui_manager.get_ipc_tree()
        assert tree["documents"][0]["coordinate_space"] == "window"

        scroll_doc = rt.ui_manager.load_string(
            '<ui><scroll id="s" style="width:100px; height:40px;"><input id="i" value="abc" style="height:60px;" /></scroll></ui>'
        )
        rt.step_once()
        scroll_el = scroll_doc.query("#s")
        input_el = scroll_doc.query("#i")
        assert scroll_el is not None and input_el is not None
        scroll_el.scroll_to(12.0)

        scroll_detail = rt.ui_manager.get_ipc_node_detail(scroll_doc.doc_id, scroll_el.node_id)
        input_detail = rt.ui_manager.get_ipc_node_detail(scroll_doc.doc_id, input_el.node_id)
        assert scroll_detail is not None and scroll_detail["scroll_offset"] == [0.0, 12.0]
        assert input_detail is not None and input_detail["value"] == "abc"
        import tomllib

        pyproject_version = tomllib.loads(
            (Path(__file__).resolve().parent.parent / "pyproject.toml").read_text("utf-8")
        )["project"]["version"]
        assert divyr.__version__ == pyproject_version
        assert divyr.ENGINE_VERSION == divyr.__version__
    finally:
        divyr.runtime._active_runtime = prev_rt
        divyr.set_active_scheduler(prev_sched)
