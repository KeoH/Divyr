"""Lightweight 3D math primitives (right-handed Y-up, -Z forward)."""

from __future__ import annotations

import math
from dataclasses import dataclass
from typing import Iterable


@dataclass(slots=True)
class Vec2:
    """2D floating-point vector."""

    x: float = 0.0
    y: float = 0.0

    def __add__(self, other: Vec2 | tuple[float, float]) -> Vec2:
        ox, oy = (other.x, other.y) if isinstance(other, Vec2) else (float(other[0]), float(other[1]))
        return Vec2(self.x + ox, self.y + oy)

    def __sub__(self, other: Vec2 | tuple[float, float]) -> Vec2:
        ox, oy = (other.x, other.y) if isinstance(other, Vec2) else (float(other[0]), float(other[1]))
        return Vec2(self.x - ox, self.y - oy)

    def __mul__(self, scalar: float) -> Vec2:
        s = float(scalar)
        return Vec2(self.x * s, self.y * s)

    def __rmul__(self, scalar: float) -> Vec2:
        return self.__mul__(scalar)

    def __truediv__(self, scalar: float) -> Vec2:
        s = float(scalar)
        return Vec2(self.x / s, self.y / s)

    def __neg__(self) -> Vec2:
        return Vec2(-self.x, -self.y)

    def dot(self, other: Vec2) -> float:
        return self.x * other.x + self.y * other.y

    def length_sq(self) -> float:
        return self.x * self.x + self.y * self.y

    def length(self) -> float:
        return math.hypot(self.x, self.y)

    def normalized(self) -> Vec2:
        ln = self.length()
        if ln <= 1e-8:
            return Vec2(0.0, 0.0)
        return Vec2(self.x / ln, self.y / ln)

    def to_tuple(self) -> tuple[float, float]:
        return (float(self.x), float(self.y))

    def to_list(self) -> list[float]:
        return [float(self.x), float(self.y)]


@dataclass(slots=True)
class Vec3:
    """3D floating-point vector (right-handed: +X right, +Y up, -Z forward)."""

    x: float = 0.0
    y: float = 0.0
    z: float = 0.0

    @classmethod
    def from_any(cls, value: Vec3 | Iterable[float]) -> Vec3:
        if isinstance(value, Vec3):
            return Vec3(float(value.x), float(value.y), float(value.z))
        seq = list(value)
        if len(seq) != 3:
            raise ValueError(f"Expected 3 components for Vec3, got {len(seq)}")
        return cls(float(seq[0]), float(seq[1]), float(seq[2]))

    @classmethod
    def zero(cls) -> Vec3:
        return cls(0.0, 0.0, 0.0)

    @classmethod
    def one(cls) -> Vec3:
        return cls(1.0, 1.0, 1.0)

    @classmethod
    def up(cls) -> Vec3:
        return cls(0.0, 1.0, 0.0)

    @classmethod
    def down(cls) -> Vec3:
        return cls(0.0, -1.0, 0.0)

    @classmethod
    def forward(cls) -> Vec3:
        return cls(0.0, 0.0, -1.0)

    @classmethod
    def right(cls) -> Vec3:
        return cls(1.0, 0.0, 0.0)

    def copy(self) -> Vec3:
        return Vec3(self.x, self.y, self.z)

    def __iter__(self):
        yield self.x
        yield self.y
        yield self.z

    def __getitem__(self, idx: int) -> float:
        if idx == 0:
            return self.x
        if idx == 1:
            return self.y
        if idx == 2:
            return self.z
        raise IndexError(idx)

    def __add__(self, other: Vec3 | Iterable[float]) -> Vec3:
        o = other if isinstance(other, Vec3) else Vec3.from_any(other)
        return Vec3(self.x + o.x, self.y + o.y, self.z + o.z)

    def __sub__(self, other: Vec3 | Iterable[float]) -> Vec3:
        o = other if isinstance(other, Vec3) else Vec3.from_any(other)
        return Vec3(self.x - o.x, self.y - o.y, self.z - o.z)

    def __mul__(self, scalar: float) -> Vec3:
        s = float(scalar)
        return Vec3(self.x * s, self.y * s, self.z * s)

    def __rmul__(self, scalar: float) -> Vec3:
        return self.__mul__(scalar)

    def __truediv__(self, scalar: float) -> Vec3:
        s = float(scalar)
        return Vec3(self.x / s, self.y / s, self.z / s)

    def __neg__(self) -> Vec3:
        return Vec3(-self.x, -self.y, -self.z)

    def dot(self, other: Vec3) -> float:
        return self.x * other.x + self.y * other.y + self.z * other.z

    def cross(self, other: Vec3) -> Vec3:
        return Vec3(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )

    def length_sq(self) -> float:
        return self.x * self.x + self.y * self.y + self.z * self.z

    def length(self) -> float:
        return math.sqrt(self.length_sq())

    def normalized(self) -> Vec3:
        ln = self.length()
        if ln <= 1e-8:
            return Vec3(0.0, 0.0, 0.0)
        return Vec3(self.x / ln, self.y / ln, self.z / ln)

    def distance_to(self, other: Vec3 | Iterable[float]) -> float:
        o = other if isinstance(other, Vec3) else Vec3.from_any(other)
        return (self - o).length()

    def lerp(self, other: Vec3 | Iterable[float], t: float) -> Vec3:
        o = other if isinstance(other, Vec3) else Vec3.from_any(other)
        k = float(t)
        return Vec3(
            self.x + (o.x - self.x) * k,
            self.y + (o.y - self.y) * k,
            self.z + (o.z - self.z) * k,
        )

    def to_tuple(self) -> tuple[float, float, float]:
        return (float(self.x), float(self.y), float(self.z))

    def to_list(self, precision: int | None = None) -> list[float]:
        if precision is None:
            return [float(self.x), float(self.y), float(self.z)]
        return [
            round(float(self.x), precision),
            round(float(self.y), precision),
            round(float(self.z), precision),
        ]


@dataclass(slots=True)
class AABB:
    """Axis-aligned 3D bounding box."""

    min_point: Vec3
    max_point: Vec3

    @classmethod
    def from_center_size(cls, center: Vec3 | Iterable[float], size: Vec3 | Iterable[float]) -> AABB:
        c = Vec3.from_any(center)
        s = Vec3.from_any(size)
        hx, hy, hz = abs(s.x) * 0.5, abs(s.y) * 0.5, abs(s.z) * 0.5
        return cls(
            Vec3(c.x - hx, c.y - hy, c.z - hz),
            Vec3(c.x + hx, c.y + hy, c.z + hz),
        )

    @property
    def center(self) -> Vec3:
        return Vec3(
            (self.min_point.x + self.max_point.x) * 0.5,
            (self.min_point.y + self.max_point.y) * 0.5,
            (self.min_point.z + self.max_point.z) * 0.5,
        )

    @property
    def size(self) -> Vec3:
        return Vec3(
            max(0.0, self.max_point.x - self.min_point.x),
            max(0.0, self.max_point.y - self.min_point.y),
            max(0.0, self.max_point.z - self.min_point.z),
        )

    @property
    def half_extents(self) -> Vec3:
        s = self.size
        return Vec3(s.x * 0.5, s.y * 0.5, s.z * 0.5)

    def intersects(self, other: AABB) -> bool:
        return (
            self.min_point.x <= other.max_point.x
            and self.max_point.x >= other.min_point.x
            and self.min_point.y <= other.max_point.y
            and self.max_point.y >= other.min_point.y
            and self.min_point.z <= other.max_point.z
            and self.max_point.z >= other.min_point.z
        )

    def contains_point(self, point: Vec3 | Iterable[float]) -> bool:
        p = Vec3.from_any(point)
        return (
            self.min_point.x <= p.x <= self.max_point.x
            and self.min_point.y <= p.y <= self.max_point.y
            and self.min_point.z <= p.z <= self.max_point.z
        )

    def expanded(self, margin: float) -> AABB:
        m = float(margin)
        return AABB(
            Vec3(self.min_point.x - m, self.min_point.y - m, self.min_point.z - m),
            Vec3(self.max_point.x + m, self.max_point.y + m, self.max_point.z + m),
        )

    def translated(self, offset: Vec3 | Iterable[float]) -> AABB:
        o = Vec3.from_any(offset)
        return AABB(self.min_point + o, self.max_point + o)


@dataclass(slots=True)
class Ray:
    """3D ray defined by an origin and normalized direction."""

    origin: Vec3
    direction: Vec3

    def __post_init__(self) -> None:
        self.origin = Vec3.from_any(self.origin)
        self.direction = Vec3.from_any(self.direction).normalized()

    def at(self, t: float) -> Vec3:
        return self.origin + self.direction * float(t)

    def intersects_aabb(self, aabb: AABB) -> tuple[float, Vec3] | None:
        """Slab intersection returning `(distance, hit_normal)` or None."""
        tmin = -math.inf
        tmax = math.inf
        hit_normal = Vec3(0.0, 1.0, 0.0)

        axes = (
            (self.origin.x, self.direction.x, aabb.min_point.x, aabb.max_point.x, Vec3(1, 0, 0)),
            (self.origin.y, self.direction.y, aabb.min_point.y, aabb.max_point.y, Vec3(0, 1, 0)),
            (self.origin.z, self.direction.z, aabb.min_point.z, aabb.max_point.z, Vec3(0, 0, 1)),
        )
        for orig, d, bmin, bmax, axis_vec in axes:
            if abs(d) < 1e-8:
                if orig < bmin or orig > bmax:
                    return None
                continue
            inv_d = 1.0 / d
            t1 = (bmin - orig) * inv_d
            t2 = (bmax - orig) * inv_d
            n1 = -axis_vec
            if t1 > t2:
                t1, t2 = t2, t1
                n1 = axis_vec
            if t1 > tmin:
                tmin = t1
                hit_normal = n1
            if t2 < tmax:
                tmax = t2
            if tmin > tmax:
                return None

        if tmax < 0.0:
            return None
        if tmin >= 0.0:
            return (tmin, hit_normal)
        return (0.0, -self.direction)

    def intersects_sphere(self, center: Vec3 | Iterable[float], radius: float) -> tuple[float, Vec3] | None:
        """Ray-sphere intersection returning `(distance, hit_normal)` or None."""
        c = Vec3.from_any(center)
        r = max(0.0, float(radius))
        oc = self.origin - c
        b = oc.dot(self.direction)
        c_val = oc.dot(oc) - r * r
        disc = b * b - c_val
        if disc < 0.0:
            return None
        sqrt_disc = math.sqrt(disc)
        t = -b - sqrt_disc
        if t < 0.0:
            t = -b + sqrt_disc
        if t < 0.0:
            return None
        hit_pt = self.at(t)
        normal = (hit_pt - c).normalized()
        return (t, normal)

    def intersects_plane_y(self, plane_y: float = 0.0) -> float | None:
        if abs(self.direction.y) < 1e-8:
            return None
        t = (plane_y - self.origin.y) / self.direction.y
        return t if t >= 0.0 else None


def forward_from_euler(pitch_deg: float = 0.0, yaw_deg: float = 0.0) -> Vec3:
    """Return unit forward vector in right-handed Y-up (-Z at yaw=0, pitch=0).

    Positive yaw turns left (CCW around +Y); positive pitch looks up.
    """
    yaw = math.radians(yaw_deg)
    pitch = math.radians(pitch_deg)
    cos_p = math.cos(pitch)
    return Vec3(
        -math.sin(yaw) * cos_p,
        math.sin(pitch),
        -math.cos(yaw) * cos_p,
    ).normalized()


def right_from_yaw(yaw_deg: float = 0.0) -> Vec3:
    """Return horizontal right unit vector for a given yaw (degrees, CCW around +Y)."""
    yaw = math.radians(yaw_deg)
    return Vec3(math.cos(yaw), 0.0, -math.sin(yaw)).normalized()


def up_from_euler(pitch_deg: float = 0.0, yaw_deg: float = 0.0) -> Vec3:
    """Return local up unit vector orthogonal to forward and right."""
    fwd = forward_from_euler(pitch_deg, yaw_deg)
    right = right_from_yaw(yaw_deg)
    return right.cross(fwd).normalized()


def euler_deg_to_axis_angle(rx: float, ry: float, rz: float) -> tuple[Vec3, float]:
    """Convert intrinsic YXZ Euler angles (degrees) into `(axis, angle_deg)` for Raylib DrawModelEx."""
    if rx == 0.0 and ry == 0.0 and rz == 0.0:
        return (Vec3(0.0, 1.0, 0.0), 0.0)

    # Half-angle quaternion composition: q = qy * qx * qz
    hx = math.radians(rx) * 0.5
    hy = math.radians(ry) * 0.5
    hz = math.radians(rz) * 0.5

    cx, sx = math.cos(hx), math.sin(hx)
    cy, sy = math.cos(hy), math.sin(hy)
    cz, sz = math.cos(hz), math.sin(hz)

    qw = cy * cx * cz + sy * sx * sz
    qx = cy * sx * cz + sy * cx * sz
    qy = sy * cx * cz - cy * sx * sz
    qz = cy * cx * sz - sy * sx * cz

    qw = max(-1.0, min(1.0, qw))
    angle_rad = 2.0 * math.acos(qw)
    s = math.sqrt(max(0.0, 1.0 - qw * qw))
    if s < 1e-6:
        return (Vec3(0.0, 1.0, 0.0), 0.0)
    return (Vec3(qx / s, qy / s, qz / s), math.degrees(angle_rad))


def quat_to_euler_deg(qx: float, qy: float, qz: float, qw: float) -> tuple[float, float, float]:
    """Convert quaternion `(x, y, z, w)` to `(rx, ry, rz)` Euler degrees."""
    # Pitch (X)
    sinp = 2.0 * (qw * qx - qy * qz)
    pitch = math.asin(max(-1.0, min(1.0, sinp)))
    # Yaw (Y)
    siny_cosp = 2.0 * (qw * qy + qx * qz)
    cosy_cosp = 1.0 - 2.0 * (qx * qx + qy * qy)
    yaw = math.atan2(siny_cosp, cosy_cosp)
    # Roll (Z)
    sinr_cosp = 2.0 * (qw * qz + qx * qy)
    cosr_cosp = 1.0 - 2.0 * (qx * qx + qz * qz)
    roll = math.atan2(sinr_cosp, cosr_cosp)
    return (math.degrees(pitch), math.degrees(yaw), math.degrees(roll))
