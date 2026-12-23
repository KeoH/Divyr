"""Tests for Scroll, Camera target following/smoothing/bounds, and Tilemap JSON."""

import json
from pathlib import Path

from divyr import Camera, Process, Rect, ScrollManager, Surface, Tilemap


def test_tilemap_json_load_and_collision(tmp_path: Path):
    # Create a tiny .dfpg
    dfpg = tmp_path / "tiles.dfpg"
    dfpg.mkdir()
    tile = Surface((16, 16), (120, 80, 40, 255))
    tile.save(dfpg / "brick.png")
    (dfpg / "atlas.json").write_text(
        json.dumps(
            {
                "version": "1.0",
                "name": "tiles",
                "graphs": [{"id": 1, "alias": "brick", "image": "brick.png"}],
            }
        ),
        encoding="utf-8",
    )

    map_data = {
        "version": "1.0",
        "width": 4,
        "height": 3,
        "tile_size": 16,
        "fpg": "tiles.dfpg",
        "layers": [
            {
                "name": "bg",
                "parallax_x": 0.5,
                "parallax_y": 0.5,
                "solid": False,
                "tiles": [
                    [1, 0, 0, 0],
                    [0, 0, 0, 0],
                    [0, 0, 0, 0],
                ],
            },
            {
                "name": "ground",
                "parallax_x": 1.0,
                "parallax_y": 1.0,
                "solid": True,
                "tiles": [
                    [0, 0, 0, 0],
                    [0, 0, 1, 0],
                    [1, 1, 1, 1],
                ],
            },
        ],
    }
    map_file = tmp_path / "level1.tilemap.json"
    map_file.write_text(json.dumps(map_data), encoding="utf-8")

    tm = Tilemap.load(map_file)
    assert tm.width == 4 and tm.height == 3 and tm.tile_size == 16
    assert tm.pixel_width == 64 and tm.pixel_height == 48
    assert tm.fpg is not None

    # Non-solid bg tile at (4, 4) is NOT solid
    assert tm.tile_at(4, 4, layer_name="bg") == 1
    assert not tm.is_solid(4, 4)

    # Solid tile at col=2, row=1 -> x in [32, 48), y in [16, 32)
    assert tm.is_solid(35, 20)
    assert tm.is_solid(5, 40)  # ground row 2
    assert not tm.is_solid(5, 20)

    # AABB collision
    assert tm.collides_rect(30, 18, 6, 6)
    assert not tm.collides_rect(0, 0, 16, 16)

    # Render onto a canvas
    canvas = Surface((64, 48), (0, 0, 0, 255))
    tm.render(canvas, 0, 0, Rect(0, 0, 64, 48))
    assert canvas.get_at((40, 24))[:3] == (120, 80, 40)


def test_camera_follow_smoothing_and_bounds():
    target = Process(x=200, y=100)
    cam = Camera(
        width=100,
        height=80,
        target=target,
        smoothing=0.5,
        bounds=(0.0, 0.0, 400.0, 300.0),
    )

    # Desired camera x = 200 - 50 = 150, y = 100 - 40 = 60
    cam.update()
    assert cam.x == 75.0
    assert cam.y == 30.0

    # Multiple updates converge toward (150, 60)
    for _ in range(20):
        cam.update()
    assert abs(cam.x - 150.0) < 0.01
    assert abs(cam.y - 60.0) < 0.01

    # Clamping to bounds
    target.x = 1000
    target.y = -500
    cam.smoothing = 1.0
    cam.update()
    assert cam.x == 300.0  # 400 - 100
    assert cam.y == 0.0


def test_scroll_manager_parallax_and_tiling():
    sm = ScrollManager(64, 64)
    scroll = sm.start_scroll(0)
    bg = Surface((16, 16), (10, 20, 30, 255))
    layer = scroll.add_layer(bg, parallax_x=0.5, tile_x=True, tile_y=True, auto_speed_x=2.0)

    sm.update()
    assert layer.offset_x == 2.0

    canvas = Surface((64, 64), (0, 0, 0, 255))
    sm.render(canvas, {0: Rect(0, 0, 64, 64)})
    assert canvas.get_at((60, 60))[:3] == (10, 20, 30)
