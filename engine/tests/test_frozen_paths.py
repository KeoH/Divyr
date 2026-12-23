"""Tests for PyInstaller / frozen bundle resource resolution (`sys.frozen` + `sys._MEIPASS`)."""

import json
import sys
from pathlib import Path

from divyr import (
    Process,
    Surface,
    Tilemap,
    bundle_dir,
    frame,
    is_frozen,
    load_fpg,
    load_project_config,
    resolve_resource_path,
    run,
)


def test_frozen_meipass_resource_resolution(tmp_path: Path, monkeypatch):
    # Simulate PyInstaller bundle extracted to `meipass_dir`, while CWD is an unrelated `dist/` dir
    meipass_dir = tmp_path / "_MEI12345"
    assets_dir = meipass_dir / "assets"
    dfpg_dir = assets_dir / "sprites.dfpg"
    dfpg_dir.mkdir(parents=True)
    models_dir = meipass_dir / "models"
    models_dir.mkdir(parents=True)
    (models_dir / "hero.glb").write_bytes(b"glTF")

    dist_dir = tmp_path / "dist"
    dist_dir.mkdir()

    # Create divyr.toml in _MEIPASS
    (meipass_dir / "divyr.toml").write_text(
        '[project]\nname = "frozen_demo"\nresolution = [256, 192]\nfps = 60\nscale = 2\nwindow_title = "Frozen Demo"\nmode = "2.5d"\n',
        encoding="utf-8",
    )

    # Create FPG in _MEIPASS/assets/sprites.dfpg
    img = Surface((16, 16), (40, 200, 120, 255))
    img.save(dfpg_dir / "tile.png")
    (dfpg_dir / "atlas.json").write_text(
        json.dumps(
            {
                "version": "1.0",
                "name": "frozen_sprites",
                "graphs": [{"id": 1, "alias": "tile", "image": "tile.png"}],
            }
        ),
        encoding="utf-8",
    )

    # Create Tilemap in _MEIPASS/assets/level1.tilemap.json referencing "assets/sprites.dfpg"
    (assets_dir / "level1.tilemap.json").write_text(
        json.dumps(
            {
                "version": "1.0",
                "width": 2,
                "height": 2,
                "tile_size": 16,
                "fpg": "assets/sprites.dfpg",
                "layers": [
                    {
                        "name": "solid",
                        "parallax_x": 1.0,
                        "parallax_y": 1.0,
                        "solid": True,
                        "tiles": [[0, 0], [1, 1]],
                    }
                ],
            }
        ),
        encoding="utf-8",
    )

    # Create a dummy audio file in _MEIPASS/assets/hit.wav
    audio_file = assets_dir / "hit.wav"
    audio_file.write_bytes(b"RIFF")

    # Switch CWD to dist/ and mock PyInstaller frozen environment
    monkeypatch.chdir(dist_dir)
    monkeypatch.setattr(sys, "frozen", True, raising=False)
    monkeypatch.setattr(sys, "_MEIPASS", str(meipass_dir), raising=False)

    assert is_frozen() is True
    assert bundle_dir() == meipass_dir

    # 1. divyr.toml resolved from _MEIPASS
    cfg = load_project_config("divyr.toml")
    assert cfg.name == "frozen_demo"
    assert cfg.resolution == (256, 192)
    assert cfg.window_title == "Frozen Demo"
    assert cfg.mode == "2.5d"

    # 2. FPG resolved from _MEIPASS via relative path
    fpg = load_fpg("assets/sprites.dfpg")
    assert fpg.get("tile") is not None

    # 3. FPG & 3D model resolved even if caller passed a non-existent absolute path
    fpg_abs = load_fpg(dist_dir / "assets" / "sprites.dfpg")
    assert fpg_abs.get(1) is not None
    assert resolve_resource_path(dist_dir / "models" / "hero.glb") == (models_dir / "hero.glb").resolve()

    # 4. Tilemap and its referenced FPG resolved from _MEIPASS
    tm = Tilemap.load("assets/level1.tilemap.json")
    assert tm.fpg is not None
    assert tm.is_solid(8, 24)
    assert not tm.is_solid(8, 8)

    # 5. Audio path resolved from _MEIPASS
    assert resolve_resource_path("assets/hit.wav") == audio_file.resolve()

    # 6. divyr.run() automatically picks up divyr.toml from _MEIPASS when launched from dist/
    class OneShot(Process):
        def main(self):
            yield frame()

    rt = run(OneShot, headless=True, max_frames=2)
    assert rt.width == 256
    assert rt.height == 192
    assert rt.title == "Frozen Demo"
    assert rt.mode == "2.5d"
