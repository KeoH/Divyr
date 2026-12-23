"""2D dynamic lighting manager (`Light2D`, `Lighting2D`) composited via `lightmap_2d.fs`."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any


@dataclass
class Light2D:
    """Point light in 2D logical screen/world space."""

    x: float
    y: float
    radius: float = 120.0
    color: tuple[int, int, int] = (255, 255, 200)
    intensity: float = 1.0
    enabled: bool = True
    name: str | None = None

    def __post_init__(self) -> None:
        self.x = float(self.x)
        self.y = float(self.y)
        self.radius = max(1.0, float(self.radius))
        self.color = (
            max(0, min(255, int(self.color[0]))),
            max(0, min(255, int(self.color[1]))),
            max(0, min(255, int(self.color[2]))),
        )
        self.intensity = max(0.0, float(self.intensity))
        self.enabled = bool(self.enabled)

    def to_dict(self) -> dict[str, Any]:
        return {
            "name": self.name,
            "x": round(self.x, 2),
            "y": round(self.y, 2),
            "radius": round(self.radius, 2),
            "color": list(self.color),
            "intensity": round(self.intensity, 3),
            "enabled": self.enabled,
        }


class Lighting2D:
    """Manages active 2D point lights and ambient color for the 2D lightmap pass."""

    def __init__(self) -> None:
        self.lights: list[Light2D] = []
        self.ambient_color: tuple[int, int, int] = (40, 40, 60)
        self.enabled: bool = False

    def add_light(
        self,
        x: float,
        y: float,
        radius: float = 120.0,
        color: tuple[int, int, int] = (255, 255, 200),
        intensity: float = 1.0,
        *,
        name: str | None = None,
    ) -> Light2D:
        light = Light2D(
            x=x,
            y=y,
            radius=radius,
            color=color,
            intensity=intensity,
            name=name,
        )
        self.lights.append(light)
        self.enabled = True
        return light

    def remove_light(self, light: Light2D) -> bool:
        if light in self.lights:
            self.lights.remove(light)
            if not self.lights:
                self.enabled = False
            return True
        return False

    def set_ambient(self, color: tuple[int, int, int] = (40, 40, 60)) -> None:
        self.ambient_color = (
            max(0, min(255, int(color[0]))),
            max(0, min(255, int(color[1]))),
            max(0, min(255, int(color[2]))),
        )
        self.enabled = True

    def clear(self) -> None:
        self.lights.clear()
        self.enabled = False

    @property
    def active_lights(self) -> list[Light2D]:
        return [lt for lt in self.lights if lt.enabled]

    @property
    def count(self) -> int:
        return len(self.active_lights)
