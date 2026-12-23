"""Procedural adaptive music stems (Darren Korb-inspired) and combat SFX for `styx_arena_demo`.

Generates:
- 3 phase-locked looping WAV stems (exact same length, 16-bit mono 22050Hz):
  - `assets/music/base.wav`   : Dark underworld drone + minor arpeggio
  - `assets/music/combat.wav` : Driving percussion + gritty bass riff
  - `assets/music/boon.wav`   : Ethereal harmonic shimmer (for Boon Altar / Turn() mode)
- Punchy combat SFX in `assets/sfx/`
"""

from __future__ import annotations

import math
import random
import struct
import wave
from pathlib import Path

BASE_DIR = Path(__file__).resolve().parent / "assets"
MUSIC_DIR = BASE_DIR / "music"
SFX_DIR = BASE_DIR / "sfx"
SR = 22050


def write_wav(path: Path, samples: list[float]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(SR)
        frames = bytearray()
        for s in samples:
            v = max(-1.0, min(1.0, s))
            frames.extend(struct.pack("<h", int(v * 32767.0)))
        wf.writeframes(bytes(frames))


def generate_stems() -> None:
    # 8 seconds loop at 120 BPM (16 beats) -> exact seamless loop
    bpm = 120.0
    beat_sec = 60.0 / bpm
    total_beats = 16
    duration = total_beats * beat_sec
    n = int(SR * duration)

    # D Phrygian / Underworld scale frequencies (Hz)
    arp_notes = [146.83, 155.56, 220.00, 174.61, 146.83, 220.00, 233.08, 220.00]
    bass_notes = [73.42, 73.42, 77.78, 73.42, 87.31, 82.41, 77.78, 65.41]
    choir_chord = [293.66, 440.00, 523.25, 659.25]

    base_buf = [0.0] * n
    combat_buf = [0.0] * n
    boon_buf = [0.0] * n

    rng = random.Random(42)

    for i in range(n):
        t = i / SR
        beat_pos = t / beat_sec
        step_8th = int(beat_pos * 2) % len(arp_notes)
        sub_8th = (beat_pos * 2) % 1.0

        # 1. BASE STEM: dark D2 drone + plucked underworld arpeggio
        drone = 0.22 * math.sin(math.tau * 73.42 * t) + 0.12 * math.sin(math.tau * 110.0 * t)
        f_arp = arp_notes[step_8th]
        env_arp = math.exp(-sub_8th * 6.5)
        pluck = env_arp * (0.28 * math.sin(math.tau * f_arp * t) + 0.10 * math.sin(math.tau * f_arp * 2.0 * t))
        base_buf[i] = (drone + pluck) * 0.72

        # 2. COMBAT STEM: kick on 1/3, snare on 2/4, gritty bass pulse
        beat_frac = beat_pos % 1.0
        beat_idx = int(beat_pos) % 4
        kick = 0.0
        if beat_idx in (0, 2) or (beat_idx == 3 and beat_frac >= 0.5):
            kf = (beat_frac - 0.5) if (beat_idx == 3 and beat_frac >= 0.5) else beat_frac
            k_env = math.exp(-kf * 22.0)
            k_freq = 48.0 + 110.0 * math.exp(-kf * 30.0)
            kick = 0.45 * k_env * math.sin(math.tau * k_freq * kf * beat_sec)

        snare = 0.0
        if beat_idx in (1, 3):
            s_env = math.exp(-beat_frac * 20.0)
            snare = 0.28 * s_env * (rng.uniform(-1.0, 1.0) * 0.7 + math.sin(math.tau * 185.0 * t) * 0.3)

        f_bass = bass_notes[int(beat_pos * 0.5) % len(bass_notes)]
        bass_env = math.exp(-sub_8th * 4.5)
        saw = 2.0 * ((t * f_bass) % 1.0) - 1.0
        bass = 0.22 * bass_env * max(-0.7, min(0.7, saw * 1.4))
        combat_buf[i] = (kick + snare + bass) * 0.75

        # 3. BOON / TURN() STEM: lush shimmering ethereal pad
        lfo = 0.5 + 0.5 * math.sin(math.tau * 0.25 * t)
        pad = 0.0
        for idx, cf in enumerate(choir_chord):
            detune = 1.0 + 0.003 * math.sin(math.tau * (0.3 + idx * 0.1) * t)
            pad += 0.16 * math.sin(math.tau * cf * detune * t)
        boon_buf[i] = pad * (0.65 + 0.35 * lfo)

    write_wav(MUSIC_DIR / "base.wav", base_buf)
    write_wav(MUSIC_DIR / "combat.wav", combat_buf)
    write_wav(MUSIC_DIR / "boon.wav", boon_buf)


def generate_sfx() -> None:
    rng = random.Random(1337)

    # Slash swoosh
    n = int(SR * 0.16)
    slash = []
    for i in range(n):
        t = i / SR
        p = i / n
        env = math.sin(math.pi * p) * math.exp(-p * 2.5)
        freq = 680.0 * (1.0 - p * 0.72)
        slash.append(env * (0.45 * math.sin(math.tau * freq * t) + 0.4 * rng.uniform(-1.0, 1.0)))
    write_wav(SFX_DIR / "slash.wav", slash)

    # Dash whoosh
    n = int(SR * 0.14)
    dash = []
    for i in range(n):
        t = i / SR
        p = i / n
        env = (1.0 - p) ** 1.4
        freq = 240.0 + 520.0 * (1.0 - p)
        dash.append(env * (0.35 * math.sin(math.tau * freq * t) + 0.45 * rng.uniform(-1.0, 1.0)))
    write_wav(SFX_DIR / "dash.wav", dash)

    # Heavy hit impact
    n = int(SR * 0.18)
    hit = []
    for i in range(n):
        t = i / SR
        p = i / n
        env = math.exp(-p * 11.0)
        freq = 160.0 * math.exp(-p * 4.0) + 45.0
        hit.append(env * (0.65 * math.sin(math.tau * freq * t) + 0.35 * rng.uniform(-1.0, 1.0)))
    write_wav(SFX_DIR / "hit.wav", hit)

    # Cast arcane orb
    n = int(SR * 0.22)
    cast = []
    for i in range(n):
        t = i / SR
        p = i / n
        env = math.exp(-p * 6.0)
        freq = 520.0 + 420.0 * p
        cast.append(env * (0.5 * math.sin(math.tau * freq * t) + 0.25 * math.sin(math.tau * freq * 1.5 * t)))
    write_wav(SFX_DIR / "cast.wav", cast)

    # Boon pick chime
    n = int(SR * 0.45)
    boon = []
    notes = [587.33, 880.0, 1174.66]
    for i in range(n):
        t = i / SR
        p = i / n
        val = 0.0
        for idx, f in enumerate(notes):
            delay = idx * 0.06
            if t >= delay:
                lt = t - delay
                val += 0.28 * math.exp(-lt * 6.0) * math.sin(math.tau * f * lt)
        boon.append(val)
    write_wav(SFX_DIR / "boon_pick.wav", boon)

    # Telegraph warning ping
    n = int(SR * 0.12)
    warn = []
    for i in range(n):
        t = i / SR
        p = i / n
        env = math.exp(-p * 10.0)
        warn.append(env * 0.45 * math.sin(math.tau * (440.0 + 180.0 * p) * t))
    write_wav(SFX_DIR / "telegraph.wav", warn)


if __name__ == "__main__":
    generate_stems()
    generate_sfx()
    print(f"[generate_audio] Generated 3 adaptive stems + 6 SFX in {BASE_DIR}")
