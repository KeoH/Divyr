"""Audio subsystem: streaming music and SFX with volume, pan, pitch, 3D attenuation, and headless fallback."""

from __future__ import annotations

import math
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING, Any, Iterable

from .backends.base import SoundHandle
from .math3d import Vec3
from .paths import resolve_resource_path

if TYPE_CHECKING:
    from .backends.base import EngineBackend


@dataclass(slots=True)
class MusicStemState:
    """Volume and smooth fade state for a single synchronized adaptive music stem."""

    name: str
    path: Path
    volume: float = 1.0
    target_volume: float = 1.0
    fade_speed: float = 0.0  # volume units per second (0 = instant)


class AudioManager:
    """Backend-agnostic audio manager delegating playback to the active `EngineBackend`."""

    def __init__(self, enabled: bool = True, backend: EngineBackend | None = None) -> None:
        self._enabled = bool(enabled)
        self._backend = backend
        self._initialized = False
        self._sounds: dict[str, SoundHandle] = {}
        self._stems: dict[str, MusicStemState] = {}

    def attach_backend(self, backend: EngineBackend | None) -> None:
        self._backend = backend

    def init(self) -> bool:
        if not self._enabled or self._backend is None:
            return False
        if self._initialized:
            return True
        self._initialized = self._backend.name != "headless"
        return self._initialized

    @property
    def available(self) -> bool:
        return self._initialized and self._backend is not None

    def load_sound(self, path: str | Path) -> SoundHandle | None:
        if not self.init() or self._backend is None:
            return None
        resolved = resolve_resource_path(path)
        key = str(resolved)
        if key in self._sounds:
            return self._sounds[key]
        if not resolved.is_file():
            return None
        handle = self._backend.load_sound(resolved)
        if handle is not None:
            self._sounds[key] = handle
        return handle

    def play_sound(
        self,
        sound_or_path: SoundHandle | str | Path | None,
        volume: float = 1.0,
        pan: float = 0.0,
        loops: int = 0,
        *,
        pitch: float = 1.0,
        position_3d: Vec3 | Iterable[float] | None = None,
        listener_pos: Vec3 | Iterable[float] | None = None,
        listener_right: Vec3 | Iterable[float] | None = None,
        max_distance: float = 30.0,
    ) -> SoundHandle | None:
        """Play a sound effect with `volume` (0..1), stereo `pan` (-1..+1), `pitch`, and optional 3D falloff."""
        if sound_or_path is None or not self.init() or self._backend is None:
            return None
        if isinstance(sound_or_path, (str, Path)):
            handle = self.load_sound(sound_or_path)
        else:
            handle = sound_or_path
        if handle is None:
            return None

        eff_vol = max(0.0, min(1.0, float(volume)))
        eff_pan = max(-1.0, min(1.0, float(pan)))
        eff_pitch = max(0.1, min(4.0, float(pitch)))

        if position_3d is not None and listener_pos is not None:
            src = Vec3.from_any(position_3d)
            lis = Vec3.from_any(listener_pos)
            delta = src - lis
            dist = delta.length()
            if dist >= max_distance:
                return None
            atten = max(0.0, 1.0 - (dist / max(0.01, float(max_distance))))
            eff_vol *= atten * atten
            if listener_right is not None and dist > 1e-4:
                rvec = Vec3.from_any(listener_right).normalized()
                eff_pan = max(-1.0, min(1.0, delta.normalized().dot(rvec)))
            elif dist > 1e-4:
                eff_pan = max(-1.0, min(1.0, math.copysign(min(1.0, abs(delta.x) / dist), delta.x)))

        ok = self._backend.play_sound(
            handle,
            volume=eff_vol,
            pan=eff_pan,
            pitch=eff_pitch,
            loops=int(loops),
        )
        return handle if ok else None

    def play_music(self, path: str | Path, loops: int = -1, volume: float = 1.0) -> bool:
        if not self.init() or self._backend is None:
            return False
        resolved = resolve_resource_path(path)
        if not resolved.is_file():
            return False
        return bool(
            self._backend.play_music(
                resolved,
                loops=int(loops),
                volume=max(0.0, min(1.0, float(volume))),
            )
        )

    def stop_music(self) -> None:
        if self._backend is not None:
            self._backend.stop_music()

    def set_music_volume(self, volume: float) -> None:
        if self._backend is not None:
            self._backend.set_music_volume(max(0.0, min(1.0, float(volume))))

    # ---- Adaptive Synchronized Music Stems ----

    def play_music_stems(
        self,
        stems: dict[str, str | Path],
        *,
        volumes: dict[str, float] | None = None,
        loops: int = -1,
    ) -> bool:
        """Start multiple synchronized music stems (e.g. base, combat, vocals) for adaptive mixing."""
        if not stems:
            return False
        self.stop_music_stems()
        resolved_map: dict[str, Path] = {}
        vol_map: dict[str, float] = {}
        vols_in = volumes or {}
        for name, raw_path in stems.items():
            resolved = resolve_resource_path(raw_path)
            if not resolved.is_file():
                return False
            v = max(0.0, min(1.0, float(vols_in.get(name, 1.0))))
            resolved_map[str(name)] = resolved
            vol_map[str(name)] = v
            self._stems[str(name)] = MusicStemState(
                name=str(name),
                path=resolved,
                volume=v,
                target_volume=v,
                fade_speed=0.0,
            )

        if self.init() and self._backend is not None:
            ok = bool(self._backend.play_music_stems(resolved_map, loops=int(loops), volumes=vol_map))
            if not ok:
                # Keep logical state only if headless; otherwise clear on backend error
                if self._backend.name != "headless":
                    self._stems.clear()
                    return False
            return ok or self._backend.name == "headless"
        # Headless / disabled audio still tracks logical stem mix state cleanly
        return True

    def set_stem_volume(self, name: str, volume: float, *, fade_seconds: float = 0.0) -> bool:
        """Set or smoothly crossfade a single stem's volume over `fade_seconds`."""
        state = self._stems.get(name)
        if state is None:
            return False
        target = max(0.0, min(1.0, float(volume)))
        state.target_volume = target
        fade = max(0.0, float(fade_seconds))
        if fade <= 1e-6:
            state.volume = target
            state.fade_speed = 0.0
            if self._initialized and self._backend is not None:
                self._backend.set_music_stem_volume(name, target)
        else:
            delta = abs(target - state.volume)
            state.fade_speed = delta / fade if delta > 1e-6 else 0.0
        return True

    def set_music_mix(self, mix: dict[str, float], *, fade_seconds: float = 0.5) -> None:
        """Crossfade multiple music stems simultaneously to a target volume dictionary."""
        for name, vol in mix.items():
            self.set_stem_volume(name, vol, fade_seconds=fade_seconds)

    def get_stem_volume(self, name: str) -> float:
        state = self._stems.get(name)
        return state.volume if state is not None else 0.0

    @property
    def active_stems(self) -> list[str]:
        return list(self._stems.keys())

    def stop_music_stems(self) -> None:
        self._stems.clear()
        if self._backend is not None:
            self._backend.stop_music_stems()

    def update(self, dt: float = 1.0 / 60.0) -> None:
        step_dt = max(0.0, float(dt))
        if self._stems:
            for name, state in self._stems.items():
                if state.fade_speed > 0.0 and abs(state.volume - state.target_volume) > 1e-6:
                    step = state.fade_speed * step_dt
                    if state.volume < state.target_volume:
                        state.volume = min(state.target_volume, state.volume + step)
                    else:
                        state.volume = max(state.target_volume, state.volume - step)
                    if abs(state.volume - state.target_volume) <= 1e-6:
                        state.volume = state.target_volume
                        state.fade_speed = 0.0
                    if self._initialized and self._backend is not None:
                        self._backend.set_music_stem_volume(name, state.volume)
        if self._initialized and self._backend is not None:
            self._backend.update_audio()

    def clear(self) -> None:
        self.stop_music()
        self.stop_music_stems()
        self._sounds.clear()
