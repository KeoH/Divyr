"""Tests for FPG loading, spritesheet slicing, get_point transforms, LRU cache, Z-order, regions, text, audio."""

import json
import math
from pathlib import Path

from divyr import (
    FLAG_FLIP_H,
    FLAG_FLIP_V,
    AudioManager,
    Process,
    Rect,
    Renderer,
    Surface,
    TextManager,
    create_fpg,
    load_fpg,
)
from divyr.text import render_pil_text


def test_fpg_load_and_spritesheet_slicing(tmp_path: Path):
    dfpg = tmp_path / "test.dfpg"
    dfpg.mkdir()

    # Create a 32x16 spritesheet: left 16x16 red, right 16x16 blue
    sheet = Surface((32, 16), (0, 0, 0, 0))
    sheet.fill((255, 0, 0, 255), Rect(0, 0, 16, 16))
    sheet.fill((0, 0, 255, 255), Rect(16, 0, 16, 16))
    sheet.save(dfpg / "sheet.png")

    atlas = {
        "version": "1.0",
        "name": "test_sprites",
        "graphs": [
            {
                "id": 1,
                "alias": "red_box",
                "image": "sheet.png",
                "rect": [0, 0, 16, 16],
                "control_points": [
                    {"id": 0, "x": 8, "y": 8},
                    {"id": 1, "x": 14, "y": 8},
                ],
            },
            {
                "id": 2,
                "alias": "blue_box",
                "image": "sheet.png",
                "rect": [16, 0, 16, 16],
            },
        ],
    }
    (dfpg / "atlas.json").write_text(json.dumps(atlas), encoding="utf-8")

    fpg = load_fpg(dfpg)
    assert fpg.name == "test_sprites"
    assert len(fpg) == 2
    assert fpg.get(1) is fpg.get("red_box")
    assert fpg.get(2) is fpg.get("blue_box")

    s1 = fpg[1]
    assert s1.width == 16 and s1.height == 16
    assert s1.surface.get_at((4, 4))[:3] == (255, 0, 0)
    assert s1.get_control_point(0) == (8.0, 8.0)
    assert s1.get_control_point(1) == (14.0, 8.0)

    # Point 0 defaults to (width // 2, height // 2)
    s2 = fpg["blue_box"]
    assert s2.surface.get_at((4, 4))[:3] == (0, 0, 255)
    assert s2.get_control_point(0) == (8.0, 8.0)


def test_get_point_transforms():
    fpg = create_fpg("cp_test")
    surf = Surface((20, 20), (0, 0, 0, 0))
    # Pivot at (10, 10), muzzle at (16, 10) -> local offset (+6, 0)
    fpg.add_surface(1, surf, control_points={0: (10, 10), 1: (16, 10)})

    p = Process(x=100, y=50, fpg=fpg, graph=1)

    # Identity
    assert p.get_point(0) == (100.0, 50.0)
    assert p.get_point(1) == (106.0, 50.0)

    # Horizontal flip -> (-6, 0)
    p.flags = FLAG_FLIP_H
    assert p.get_point(1) == (94.0, 50.0)

    # Scale 200% with flip H -> (-12, 0)
    p.size = 200.0
    assert p.get_point(1) == (88.0, 50.0)

    # Rotate +90 deg CCW (no flip, size 100%): (+6, 0) -> (0, -6)
    p.flags = 0
    p.size = 100.0
    p.angle = 90.0
    gx, gy = p.get_point(1)
    assert math.isclose(gx, 100.0, abs_tol=1e-6)
    assert math.isclose(gy, 44.0, abs_tol=1e-6)

    # Vertical flip with offset (0, -6)
    fpg.add_surface(2, surf, control_points={0: (10, 10), 1: (10, 4)})
    p2 = Process(x=100, y=50, fpg=fpg, graph=2, flags=FLAG_FLIP_V)
    assert p2.get_point(1) == (100.0, 56.0)


def test_renderer_z_order_lru_cache_and_regions():
    fpg = create_fpg("render_test")
    red = Surface((16, 16), (255, 0, 0, 255))
    green = Surface((16, 16), (0, 255, 0, 255))
    fpg.add_surface(1, red)
    fpg.add_surface(2, green)

    renderer = Renderer(width=64, height=64, scale=1, headless=True, clear_color=(0, 0, 0), cache_size=4)
    renderer.init()

    # Classic DIV Z-order: higher z is drawn further back, lower z in front
    back = Process(x=32, y=32, z=10, fpg=fpg, graph=1)
    back.id = 1
    front = Process(x=32, y=32, z=-5, fpg=fpg, graph=2)
    front.id = 2

    renderer.render_frame([front, back])
    assert renderer.canvas is not None
    # Front (green, z=-5) must be visible on top of back (red, z=10)
    assert renderer.canvas.get_at((32, 32))[:3] == (0, 255, 0)

    # Render again with same params -> cache hits increase
    misses_before = renderer.cache.misses
    hits_before = renderer.cache.hits
    renderer.render_frame([front, back])
    assert renderer.cache.misses == misses_before
    assert renderer.cache.hits == hits_before + 2

    # Test clipping region: region 1 restricts drawing to left half [0..20)
    renderer.define_region(1, 0, 0, 20, 64)
    front.region = 1
    renderer.render_frame([front, back])
    # At x=32, front is clipped out so back (red) shows through!
    assert renderer.canvas.get_at((32, 32))[:3] == (255, 0, 0)


def test_text_manager_and_headless_audio():
    tm = TextManager()
    tid = tm.write(10, 10, "SCORE: 100", color=(255, 255, 0), align="left")
    assert len(tm) == 1
    assert tm.update_text(tid, "SCORE: 200")

    surf = Surface((120, 40), (0, 0, 0, 255))
    tm.render(surf, {0: Rect(0, 0, 120, 40)})

    # Verify non-black pixels were drawn
    has_text_pixel = any(
        surf.get_at((x, y))[:3] != (0, 0, 0)
        for x in range(10, 110)
        for y in range(10, 30)
    )
    assert has_text_pixel
    assert tm.delete_text(tid)
    assert len(tm) == 0

    # Audio manager gracefully no-ops when disabled / headless
    audio = AudioManager(enabled=False)
    assert not audio.available
    assert audio.load_sound("nonexistent.wav") is None
    assert audio.play_sound("nonexistent.wav") is None
    assert audio.play_music("nonexistent.ogg") is False
    audio.stop_music()


def test_default_write_text_antialiased_and_legible():
    tm = TextManager()
    tid = tm.write(160, 120, "Hello from spacior!", align="center")
    entry = tm.get(tid)
    assert entry is not None
    assert entry.antialias is True
    assert entry.font_size >= 14

    # Verify rendered surface has smooth antialiased edges from bundled DejaVuSans.ttf
    font = tm._get_font(entry.font_path, entry.font_size)
    surf = render_pil_text(font, "Hello from spacior!", entry.color, antialias=entry.antialias)
    w, h = surf.get_size()
    assert 80 <= w <= 220
    assert 10 <= h <= 28

    # Check that glyph 's' has smooth alpha gradients (not collapsed 1-bit block)
    s_surf = render_pil_text(font, "s", (255, 255, 255), antialias=entry.antialias)
    alphas = {
        s_surf.get_at((x, y))[3]
        for x in range(s_surf.get_width())
        for y in range(s_surf.get_height())
    }
    assert any(0 < a < 255 for a in alphas), "Expected antialiased alpha values for crisp TTF glyph 's'"

    # Render centered onto a 320x240 canvas and verify pixels appear symmetrically around x=160
    canvas = Surface((320, 240), (15, 17, 26, 255))
    tm.render(canvas, {0: Rect(0, 0, 320, 240)})
    lit_xs = [
        x
        for x in range(320)
        for y in range(118, 142)
        if canvas.get_at((x, y))[:3] != (15, 17, 26)
    ]
    assert lit_xs
    center_x = (min(lit_xs) + max(lit_xs)) / 2.0
    assert abs(center_x - 160.0) <= 4.0
