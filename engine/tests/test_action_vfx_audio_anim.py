"""Tests for v0.10.0 Supergiant-inspired engine features:
- Adaptive synchronized music stems (`play_music_stems`, `set_stem_volume`, `set_music_mix`)
- Motion trails (`TrailRenderer`), dash afterimages (`Afterimage`), ground telegraphs (`TelegraphDecal`)
- FPG animation clips & frame events (`AnimationClip`, `AnimationController`, `atlas.json` animations)
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

import divyr
from divyr import (
    AnimationClip,
    AnimationController,
    Process,
    Surface,
    TelegraphDecal,
    TrailRenderer,
    add_telegraph,
    create_fpg,
    frame,
    get_stem_volume,
    load_fpg,
    play_music_stems,
    reset_fpg_registry,
    run,
    set_music_mix,
    set_stem_volume,
    stop_music_stems,
)


def _touch_dummy_wav(path: Path) -> Path:
    # Minimal valid 44-byte silent WAV header so file existence checks pass cleanly
    path.write_bytes(b"RIFF\x24\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x44\xac\x00\x00\x88\x58\x01\x00\x02\x00\x10\x00data\x00\x00\x00\x00")
    return path


def test_adaptive_music_stems_mix_and_fade(tmp_path: Path) -> None:
    base_wav = _touch_dummy_wav(tmp_path / "base.wav")
    combat_wav = _touch_dummy_wav(tmp_path / "combat.wav")
    vocals_wav = _touch_dummy_wav(tmp_path / "vocals.wav")

    vols_log: list[tuple[float, float, float]] = []

    def setup() -> None:
        ok = play_music_stems(
            {"base": base_wav, "combat": combat_wav, "vocals": vocals_wav},
            volumes={"base": 1.0, "combat": 0.0, "vocals": 0.0},
        )
        assert ok is True

        class MixDriver(Process):
            def main(self):
                vols_log.append((get_stem_volume("base"), get_stem_volume("combat"), get_stem_volume("vocals")))
                # Crossfade to combat mix over 0.5 seconds (30 frames @ 60fps)
                set_music_mix({"base": 0.8, "combat": 1.0, "vocals": 0.5}, fade_seconds=0.5)
                for _ in range(15):
                    yield frame()
                vols_log.append((get_stem_volume("base"), get_stem_volume("combat"), get_stem_volume("vocals")))
                for _ in range(20):
                    yield frame()
                vols_log.append((get_stem_volume("base"), get_stem_volume("combat"), get_stem_volume("vocals")))
                set_stem_volume("vocals", 0.0, fade_seconds=0.0)
                vols_log.append((get_stem_volume("base"), get_stem_volume("combat"), get_stem_volume("vocals")))
                stop_music_stems()

        MixDriver()

    run(setup=setup, headless=True, fps=60, max_frames=45)

    assert len(vols_log) == 4
    # Initial volumes
    assert vols_log[0] == (1.0, 0.0, 0.0)
    # Mid-fade (~halfway)
    assert 0.85 < vols_log[1][0] < 0.96
    assert 0.35 < vols_log[1][1] < 0.65
    assert 0.15 < vols_log[1][2] < 0.35
    # Completed fade
    assert vols_log[2] == pytest.approx((0.8, 1.0, 0.5), abs=1e-4)
    # Instant volume change
    assert vols_log[3] == pytest.approx((0.8, 1.0, 0.0), abs=1e-4)


def test_trails_afterimages_and_telegraphs_lifecycle() -> None:
    reset_fpg_registry()
    fpg = create_fpg("vfx_test")
    fpg.add_surface(1, Surface((16, 16), (220, 240, 255, 255)), alias="hero")

    observations: dict[str, object] = {}

    def setup() -> None:
        class DashHero(Process):
            def main(self):
                self.fpg = fpg
                self.graph = 1
                self.x = 20.0
                self.y = 100.0
                trail = TrailRenderer(mode="2d", lifetime=0.2, min_distance=4.0, width_start=8.0, width_end=1.0)
                trail.attach(self)

                decal_circle = add_telegraph("circle", 160.0, 100.0, radius=40.0, duration=0.5)
                decal_cone = add_telegraph("cone", 100.0, 100.0, radius=60.0, angle=45.0, arc_deg=70.0, duration=0.5)
                decal_line = add_telegraph("line", 40.0, 40.0, length=80.0, width=16.0, angle=0.0, duration=0.5)

                for i in range(10):
                    self.x += 12.0
                    if i % 3 == 0:
                        self.spawn_afterimage(lifetime=0.25, color=(120, 210, 255), alpha=180)
                    yield frame()

                rt = divyr.get_runtime()
                assert rt is not None
                observations["trail_points"] = trail.active_count
                observations["afterimages_mid"] = len(rt.vfx.afterimages)
                observations["decal_progress_mid"] = decal_circle.progress
                observations["telegraphs_mid"] = len(rt.vfx.telegraphs)
                assert decal_cone.active and decal_line.active

                trail.emitting = False
                for _ in range(35):
                    yield frame()

                observations["trail_points_end"] = trail.active_count
                observations["afterimages_end"] = len(rt.vfx.afterimages)
                observations["telegraphs_end"] = len(rt.vfx.telegraphs)

        DashHero()

    run(setup=setup, headless=True, fps=60, max_frames=50)

    assert int(observations["trail_points"]) >= 5
    assert int(observations["afterimages_mid"]) >= 2
    assert 0.25 < float(observations["decal_progress_mid"]) < 0.55
    assert int(observations["telegraphs_mid"]) == 3
    # All timed VFX expire cleanly
    assert observations["trail_points_end"] == 0
    assert observations["afterimages_end"] == 0
    assert observations["telegraphs_end"] == 0

    with pytest.raises(ValueError):
        TelegraphDecal(shape="hexagon")


def test_fpg_animation_clips_events_and_atlas_loading(tmp_path: Path) -> None:
    reset_fpg_registry()
    fpg_dir = tmp_path / "hero.dfpg"
    fpg_dir.mkdir()

    # Write 3 tiny PNG frames
    for idx in range(1, 4):
        Surface((8, 8), (idx * 60, 100, 200, 255)).save(fpg_dir / f"f{idx}.png")

    atlas = {
        "name": "hero",
        "graphs": [
            {"id": 1, "alias": "atk_1", "image": "f1.png"},
            {"id": 2, "alias": "atk_2", "image": "f2.png"},
            {"id": 3, "alias": "atk_3", "image": "f3.png"},
        ],
        "animations": {
            "attack": {
                "frames": ["atk_1", "atk_2", "atk_3"],
                "fps": 10.0,
                "loop": False,
                "events": {"0": "windup", "1": "hitbox_on", "2": "hitbox_off"},
            }
        },
    }
    (fpg_dir / "atlas.json").write_text(json.dumps(atlas), encoding="utf-8")

    fpg = load_fpg(fpg_dir)
    clip = fpg.get_animation("attack")
    assert isinstance(clip, AnimationClip)
    assert clip.frames == ["atk_1", "atk_2", "atk_3"]
    assert clip.events == {0: "windup", 1: "hitbox_on", 2: "hitbox_off"}

    fired_all: list[str] = []
    graphs_seen: list[object] = []

    def setup() -> None:
        class Fighter(Process):
            def main(self):
                self.fpg = fpg
                fired_all.extend(self.play_anim("attack"))
                graphs_seen.append(self.graph)
                for _ in range(25):
                    fired_all.extend(self.step_anim(1.0 / 60.0))
                    if self.graph != graphs_seen[-1]:
                        graphs_seen.append(self.graph)
                    yield frame()

        Fighter()

    run(setup=setup, headless=True, fps=60, max_frames=30)

    assert graphs_seen == ["atk_1", "atk_2", "atk_3"]
    assert fired_all == ["windup", "hitbox_on", "hitbox_off"]

    # Also test looping clip directly via AnimationController
    loop_clip = fpg.add_animation("idle", [1, 2], fps=10.0, loop=True, events={0: "step"})
    ctrl = AnimationController(fpg=fpg)
    assert ctrl.play(loop_clip) == ["step"]
    assert ctrl.update(0.1) == []
    assert ctrl.current_graph == 2
    assert ctrl.update(0.1) == ["step"]
    assert ctrl.current_graph == 1
    assert ctrl.finished is False
