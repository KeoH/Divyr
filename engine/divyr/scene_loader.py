"""Declarative 3D/2.5D scene loader (`*.scene.json`) shared with `divyr-studio`'s Scene3DEditor."""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable

from .collision3d import BoxCollider, CapsuleCollider, SphereCollider, StaticCollider3D
from .fpg import load_fpg, resolve_fpg
from .math3d import AABB, Vec3
from .models import create_cube_model, create_cylinder_model, create_plane_model, create_sphere_model, load_model
from .paths import resolve_resource_path
from .process import frame
from .process3d import Process3D
from .scene3d import Camera3D, FogConfig, Light3D, Skybox


class _StaticSceneActor(Process3D):
    """Default passive `Process3D` spawned for decorative scene models/billboards."""

    def main(self):
        while True:
            yield frame()


@dataclass
class LoadedScene3D:
    """Result object returned by `load_scene_3d(path, registry=...)`."""

    path: Path
    version: str = "1.0"
    mode: str = "3d"
    camera: Camera3D | None = None
    skybox: Skybox | None = None
    fog: FogConfig | None = None
    post_effects: list[str] = field(default_factory=list)
    lights: list[Light3D] = field(default_factory=list)
    entities: list[Any] = field(default_factory=list)
    colliders: list[StaticCollider3D] = field(default_factory=list)
    spawned_by_name: dict[str, Any] = field(default_factory=dict)


def _build_collider(raw: dict[str, Any] | None) -> BoxCollider | SphereCollider | CapsuleCollider | None:
    if not isinstance(raw, dict):
        return None
    kind = str(raw.get("kind", "box")).strip().lower()
    off_raw = raw.get("offset", [0.0, 0.0, 0.0])
    offset = (float(off_raw[0]), float(off_raw[1]), float(off_raw[2]))
    is_trigger = bool(raw.get("is_trigger", False))
    if kind == "sphere":
        return SphereCollider(radius=float(raw.get("radius", 0.5)), offset=offset, is_trigger=is_trigger)
    if kind == "capsule":
        return CapsuleCollider(
            radius=float(raw.get("radius", 0.4)),
            height=float(raw.get("height", 1.6)),
            offset=offset,
            is_trigger=is_trigger,
        )
    sz = raw.get("size", [1.0, 1.0, 1.0])
    return BoxCollider(size=(float(sz[0]), float(sz[1]), float(sz[2])), offset=offset, is_trigger=is_trigger)


def _resolve_scene_model(model_ref: str | None, extra_bases: list[Path]) -> Any:
    if not model_ref:
        return None
    ref = str(model_ref).strip()
    if ref == "mesh:cube":
        return create_cube_model()
    if ref == "mesh:plane":
        return create_plane_model()
    if ref == "mesh:sphere":
        return create_sphere_model()
    if ref == "mesh:cylinder":
        return create_cylinder_model()
    resolved = resolve_resource_path(ref, extra_bases=extra_bases)
    if resolved.is_file():
        return load_model(resolved)
    return ref


def load_scene_3d(
    path: str | Path,
    registry: dict[str, Callable[..., Any]] | None = None,
    *,
    apply_to_runtime: bool = True,
) -> LoadedScene3D:
    """Load a `*.scene.json` file, configure camera/lights/skybox/fog/post-effects, and spawn entities.

    Shared schema with `divyr-studio`'s `Scene3DEditor`:
    ```json
    {
      "version": "1.0",
      "mode": "2.5d" | "3d",
      "camera": {"position": [x,y,z], "target": [x,y,z], "up": [0,1,0], "fov": 45, "projection": "perspective"},
      "skybox": {"top_color": [r,g,b], "bottom_color": [r,g,b], "enabled": true},
      "fog": {"enabled": true, "color": [r,g,b], "start": 15, "end": 80, "density": 0.02},
      "post_effects": ["vignette", "bloom"],
      "lights": [{"name": "sun", "kind": "directional", "position": [...], "direction": [...], "color": [...], "intensity": 1.0, "cast_shadows": false}],
      "entities": [
        {
          "name": "hero",
          "kind": "model" | "billboard" | "collider" | "spawn",
          "process_class": "Hero",
          "model": "assets/models/level1.glb",
          "fpg": "assets/sprites.dfpg",
          "graph": "hero_idle",
          "sprite_mode": "quad_upright",
          "blob_shadow": true,
          "position": [0, 1, 0],
          "rotation": [0, 0, 0],
          "scale": [1, 1, 1],
          "color": [255, 255, 255],
          "collider": {"kind": "box", "size": [1, 1, 1]},
          "extras": {}
        }
      ]
    }
    ```
    """
    from .runtime import get_runtime

    scene_path = resolve_resource_path(path)
    if not scene_path.is_file():
        raise FileNotFoundError(f"Scene file not found: {scene_path}")

    with scene_path.open("r", encoding="utf-8") as fh:
        data = json.load(fh)

    extra_bases = [scene_path.parent, scene_path.parent.parent]
    rt = get_runtime() if apply_to_runtime else None

    result = LoadedScene3D(
        path=scene_path,
        version=str(data.get("version", "1.0")),
        mode=str(data.get("mode", "3d")).lower(),
    )

    # 1. Camera
    cam_raw = data.get("camera")
    if isinstance(cam_raw, dict):
        cam = Camera3D(
            position=cam_raw.get("position", [0.0, 4.0, 10.0]),
            target=cam_raw.get("target", [0.0, 0.0, 0.0]),
            up=cam_raw.get("up", [0.0, 1.0, 0.0]),
            fov=float(cam_raw.get("fov", 45.0)),
            projection=str(cam_raw.get("projection", "perspective")),
            near=float(cam_raw.get("near", 0.1)),
            far=float(cam_raw.get("far", 1000.0)),
        )
        result.camera = cam
        if rt is not None:
            rt.scene_3d.set_camera(cam)

    # 2. Skybox
    sky_raw = data.get("skybox")
    if isinstance(sky_raw, dict):
        tc = sky_raw.get("top_color", [24, 34, 64])
        bc = sky_raw.get("bottom_color", [92, 148, 212])
        sky = Skybox(
            top_color=(int(tc[0]), int(tc[1]), int(tc[2])),
            bottom_color=(int(bc[0]), int(bc[1]), int(bc[2])),
            texture_path=sky_raw.get("texture_path"),
            enabled=bool(sky_raw.get("enabled", True)),
        )
        result.skybox = sky
        if rt is not None:
            rt.scene_3d.skybox = sky

    # 3. Fog
    fog_raw = data.get("fog")
    if isinstance(fog_raw, dict):
        fc = fog_raw.get("color", [20, 24, 36])
        fog = FogConfig(
            enabled=bool(fog_raw.get("enabled", True)),
            color=(int(fc[0]), int(fc[1]), int(fc[2])),
            density=float(fog_raw.get("density", 0.02)),
            start=float(fog_raw.get("start", 15.0)),
            end=float(fog_raw.get("end", 80.0)),
        )
        result.fog = fog
        if rt is not None:
            rt.scene_3d.set_fog(fog)

    # 4. Post-processing effects
    raw_effects = data.get("post_effects", [])
    if isinstance(raw_effects, list):
        for eff in raw_effects:
            if isinstance(eff, str):
                result.post_effects.append(eff)
                if rt is not None:
                    rt.vfx.post_process.add(eff)
            elif isinstance(eff, dict) and eff.get("name"):
                ename = str(eff["name"])
                params = eff.get("params", {})
                result.post_effects.append(ename)
                if rt is not None:
                    rt.vfx.post_process.add(ename, **(params if isinstance(params, dict) else {}))

    # 5. Lights
    if rt is not None and data.get("lights") is not None:
        rt.scene_3d.clear_lights()
    for lt_raw in data.get("lights", []):
        if not isinstance(lt_raw, dict):
            continue
        col = lt_raw.get("color", [255, 255, 255])
        lt = Light3D(
            kind=str(lt_raw.get("kind", "directional")),
            position=lt_raw.get("position", [0.0, 10.0, 0.0]),
            direction=lt_raw.get("direction", [-0.4, -1.0, -0.3]),
            color=(int(col[0]), int(col[1]), int(col[2])),
            intensity=float(lt_raw.get("intensity", 1.0)),
            enabled=bool(lt_raw.get("enabled", True)),
            name=lt_raw.get("name"),
            cast_shadows=bool(lt_raw.get("cast_shadows", False)),
            shadow_bias=float(lt_raw.get("shadow_bias", 0.005)),
        )
        result.lights.append(lt)
        if rt is not None:
            rt.scene_3d.add_light(lt)

    # 6. Entities
    reg = registry or {}
    for ent in data.get("entities", []):
        if not isinstance(ent, dict):
            continue
        name = str(ent.get("name") or "entity")
        kind = str(ent.get("kind", "model")).strip().lower()
        pos = ent.get("position", [0.0, 0.0, 0.0])
        rot = ent.get("rotation", [0.0, 0.0, 0.0])
        scl = ent.get("scale", [1.0, 1.0, 1.0])
        col_raw = ent.get("color", [255, 255, 255])
        color = (int(col_raw[0]), int(col_raw[1]), int(col_raw[2]))
        extras = ent.get("extras") if isinstance(ent.get("extras"), dict) else {}

        if kind == "collider":
            col_spec = ent.get("collider") if isinstance(ent.get("collider"), dict) else {}
            sz = col_spec.get("size", scl)
            aabb = AABB.from_center_size(
                Vec3(float(pos[0]), float(pos[1]), float(pos[2])),
                Vec3(float(sz[0]), float(sz[1]), float(sz[2])),
            )
            if rt is not None:
                sc = rt.collision_system_3d.add_static_collider(aabb, name=name, tag="scene")
            else:
                sc = StaticCollider3D(name=name, aabb=aabb, tag="scene")
            result.colliders.append(sc)
            result.spawned_by_name[name] = sc
            continue

        proc_cls_name = ent.get("process_class")
        factory: Callable[..., Any] | None = None
        if proc_cls_name and str(proc_cls_name) in reg:
            factory = reg[str(proc_cls_name)]
        elif name in reg:
            factory = reg[name]

        fpg_obj = None
        if ent.get("fpg"):
            fpg_obj = resolve_fpg(ent["fpg"])
            if fpg_obj is None:
                cand_fpg = resolve_resource_path(ent["fpg"], extra_bases=extra_bases)
                if cand_fpg.exists():
                    fpg_obj = load_fpg(cand_fpg)

        mdl_obj = _resolve_scene_model(ent.get("model"), extra_bases)
        collider_obj = _build_collider(ent.get("collider"))

        if factory is not None:
            spawned = factory(ent)
            if isinstance(spawned, Process3D):
                spawned.x = float(pos[0])
                spawned.y = float(pos[1])
                spawned.z = float(pos[2])
                spawned.rx = float(rot[0])
                spawned.ry = float(rot[1])
                spawned.rz = float(rot[2])
                spawned.scale = (float(scl[0]), float(scl[1]), float(scl[2]))
            if spawned is not None:
                result.entities.append(spawned)
                result.spawned_by_name[name] = spawned
            continue

        sprite_mode = ent.get("sprite_mode")
        if kind == "billboard" and not sprite_mode:
            sprite_mode = "billboard"

        actor = _StaticSceneActor(
            x=float(pos[0]),
            y=float(pos[1]),
            z=float(pos[2]),
            rx=float(rot[0]),
            ry=float(rot[1]),
            rz=float(rot[2]),
            scale=(float(scl[0]), float(scl[1]), float(scl[2])),
            model=mdl_obj,
            color=color,
            fpg=fpg_obj,
            graph=ent.get("graph"),
            sprite_mode=sprite_mode,
            blob_shadow=bool(ent.get("blob_shadow", False)),
            collider=collider_obj,
        )
        actor.scene_name = name
        actor.scene_extras = dict(extras)
        result.entities.append(actor)
        result.spawned_by_name[name] = actor

    return result
