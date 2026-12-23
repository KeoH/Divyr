"""Headless Blender 5.3+ Stylized Asset Baker for `styx_arena_demo` (Hades/Bastion-inspired).

Run with:
    blender --background --python examples/styx_arena_demo/blender_bake_assets.py

Features:
- Cycles CPU with OpenImageDenoise (`use_denoising=True`) and balanced lighting (no white clipping)
- Full 3D pre-rendered isometric obsidian & lava arena background (`arena_bg.png`, 640x360)
- Stylized characters & props (Hero, Sentinel, Oracle, Pillar, Brazier, Golden Boon Altar)
- Automatic subtle dark comic-style outline (1px) for crisp Supergiant-like figure/ground separation
"""

from __future__ import annotations

import json
import math
import random
from pathlib import Path

import bpy
from mathutils import Euler, Vector

OUT_DIR = Path(__file__).resolve().parent / "assets" / "styx_sprites.dfpg"
BG_PATH = Path(__file__).resolve().parent / "assets" / "arena_bg.png"
OUT_DIR.mkdir(parents=True, exist_ok=True)


def clear_scene() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)


def setup_render(res_x: int = 96, res_y: int = 96, samples: int = 24, *, transparent: bool = True) -> None:
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = samples
    scene.cycles.use_denoising = True
    scene.cycles.max_bounces = 4
    scene.cycles.diffuse_bounces = 2
    scene.cycles.glossy_bounces = 2
    scene.render.resolution_x = res_x
    scene.render.resolution_y = res_y
    scene.render.resolution_percentage = 100
    scene.render.film_transparent = transparent
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    # Filmic prevents emissive colors from blowing out into flat white!
    scene.view_settings.view_transform = "Filmic"
    scene.view_settings.look = "Medium High Contrast"
    scene.view_settings.exposure = -0.15


def setup_iso_camera_and_lights(
    ortho_scale: float = 3.2,
    target: tuple[float, float, float] = (0.0, 0.0, 0.85),
    *,
    key_energy: float = 2.2,
    rim_energy: float = 1.4,
    fill_energy: float = 0.7,
) -> bpy.types.Object:
    scene = bpy.context.scene
    cam_data = bpy.data.cameras.new("IsoCam")
    cam_data.type = "ORTHO"
    cam_data.ortho_scale = ortho_scale
    cam_obj = bpy.data.objects.new("IsoCam", cam_data)
    scene.collection.objects.link(cam_obj)
    scene.camera = cam_obj

    dist = 14.0
    elev = math.radians(35.264)
    azim = math.radians(45.0)
    tx, ty, tz = target
    cam_obj.location = Vector((
        tx + math.cos(elev) * math.cos(azim) * dist,
        ty - math.cos(elev) * math.sin(azim) * dist,
        tz + math.sin(elev) * dist,
    ))
    direction = Vector((tx, ty, tz)) - cam_obj.location
    cam_obj.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()

    def add_sun(name: str, energy: float, color: tuple[float, float, float], rot_deg: tuple[float, float, float]) -> None:
        ld = bpy.data.lights.new(name, type="SUN")
        ld.energy = energy
        ld.color = color
        ld.angle = math.radians(6.0)
        lo = bpy.data.objects.new(name, ld)
        lo.rotation_euler = Euler(tuple(math.radians(a) for a in rot_deg), "XYZ")
        scene.collection.objects.link(lo)

    add_sun("KeyWarm", key_energy, (1.0, 0.84, 0.68), (50.0, 15.0, -32.0))
    add_sun("RimCool", rim_energy, (0.36, 0.78, 1.0), (55.0, 0.0, 148.0))
    add_sun("FillPlum", fill_energy, (0.62, 0.42, 0.88), (30.0, 0.0, 68.0))

    world = bpy.data.worlds.new("StyxWorld")
    bg = world.node_tree.nodes.get("Background")
    if bg is not None:
        bg.inputs[0].default_value = (0.04, 0.03, 0.07, 1.0)
        bg.inputs[1].default_value = 0.45
    scene.world = world
    return cam_obj


def make_mat(
    name: str,
    color: tuple[float, float, float],
    *,
    roughness: float = 0.55,
    metallic: float = 0.0,
    emission: tuple[float, float, float] | None = None,
    emission_strength: float = 0.0,
) -> bpy.types.Material:
    mat = bpy.data.materials.new(name)
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    if bsdf is not None:
        bsdf.inputs["Base Color"].default_value = (*color, 1.0)
        bsdf.inputs["Roughness"].default_value = roughness
        bsdf.inputs["Metallic"].default_value = metallic
        if emission is not None and emission_strength > 0.0:
            bsdf.inputs["Emission Color"].default_value = (*emission, 1.0)
            bsdf.inputs["Emission Strength"].default_value = emission_strength
    return mat


def add_part(
    kind: str,
    name: str,
    loc: tuple[float, float, float],
    scale: tuple[float, float, float],
    mat: bpy.types.Material,
    *,
    rot_deg: tuple[float, float, float] = (0.0, 0.0, 0.0),
    parent: bpy.types.Object | None = None,
    smooth: bool = True,
    bevel: float = 0.0,
) -> bpy.types.Object:
    if kind == "cube":
        bpy.ops.mesh.primitive_cube_add(location=loc)
    elif kind == "sphere":
        bpy.ops.mesh.primitive_uv_sphere_add(segments=18, ring_count=12, location=loc)
    elif kind == "ico":
        bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=2, location=loc)
    elif kind == "cone":
        bpy.ops.mesh.primitive_cone_add(vertices=14, location=loc)
    elif kind == "cylinder":
        bpy.ops.mesh.primitive_cylinder_add(vertices=16, location=loc)
    elif kind == "hex":
        bpy.ops.mesh.primitive_cylinder_add(vertices=6, location=loc)
    elif kind == "oct":
        bpy.ops.mesh.primitive_cylinder_add(vertices=8, location=loc)
    elif kind == "torus":
        bpy.ops.mesh.primitive_torus_add(major_segments=22, minor_segments=10, location=loc)
    else:
        bpy.ops.mesh.primitive_cube_add(location=loc)

    obj = bpy.context.active_object
    obj.name = name
    obj.scale = scale
    obj.rotation_euler = Euler(tuple(math.radians(a) for a in rot_deg), "XYZ")
    obj.data.materials.append(mat)
    if bevel > 0.0:
        mod = obj.modifiers.new("Bevel", "BEVEL")
        mod.width = bevel
        mod.segments = 2
    for poly in obj.data.polygons:
        poly.use_smooth = smooth
    if parent is not None:
        obj.parent = parent
    return obj


def bake_arena_background() -> None:
    """Render a lush 3D isometric obsidian & lava arena background (640x360) inspired by Hades/Bastion."""
    clear_scene()
    setup_render(640, 360, samples=28, transparent=False)
    setup_iso_camera_and_lights(ortho_scale=16.5, target=(0.0, 0.0, 0.0), key_energy=1.6, rim_energy=0.9, fill_energy=0.5)

    m_abyss = make_mat("Abyss", (0.015, 0.010, 0.024), roughness=0.95)
    m_lava = make_mat("Lava", (0.28, 0.03, 0.02), roughness=0.65, emission=(0.55, 0.09, 0.02), emission_strength=0.45)
    m_stone_dark = make_mat("StoneDark", (0.07, 0.06, 0.11), roughness=0.78)
    m_stone_mid = make_mat("StoneMid", (0.11, 0.10, 0.16), roughness=0.72)
    m_stone_hi = make_mat("StoneHi", (0.15, 0.13, 0.21), roughness=0.68)
    m_bronze = make_mat("BronzeTrim", (0.58, 0.36, 0.13), roughness=0.38, metallic=0.82)
    m_rune = make_mat("RuneGlow", (0.26, 0.10, 0.48), roughness=0.35, emission=(0.40, 0.16, 0.72), emission_strength=0.55)

    # Deep abyss plane + moody volcanic crimson magma channels underneath
    add_part("cube", "AbyssPlane", (0.0, 0.0, -2.1), (26.0, 26.0, 0.2), m_abyss, smooth=False)
    add_part("cube", "LavaRiverA", (-4.8, 3.8, -1.75), (16.0, 1.8, 0.12), m_lava, rot_deg=(0.0, 0.0, 32.0), smooth=False)
    add_part("cube", "LavaRiverB", (4.8, -3.8, -1.75), (16.0, 1.5, 0.12), m_lava, rot_deg=(0.0, 0.0, 32.0), smooth=False)

    # Main raised basalt arena plinth (wide 16:9-friendly slab)
    arena_root = bpy.data.objects.new("ArenaRoot", None)
    arena_root.rotation_euler = Euler((0.0, 0.0, math.radians(-45.0)), "XYZ")
    bpy.context.scene.collection.objects.link(arena_root)

    # Under-foundation & main slab
    add_part("cube", "Foundation", (0.0, 0.0, -0.85), (8.2, 5.2, 0.75), m_stone_dark, parent=arena_root, smooth=False, bevel=0.08)
    add_part("cube", "MainSlab", (0.0, 0.0, -0.14), (7.9, 4.9, 0.16), m_stone_mid, parent=arena_root, smooth=False, bevel=0.05)

    # Bronze border frame rails
    for sy in (-4.82, 4.82):
        add_part("cube", f"TrimH_{sy}", (0.0, sy, 0.05), (7.92, 0.11, 0.08), m_bronze, parent=arena_root, smooth=False)
    for sx in (-7.82, 7.82):
        add_part("cube", f"TrimV_{sx}", (sx, 0.0, 0.05), (0.11, 4.90, 0.08), m_bronze, parent=arena_root, smooth=False)

    # Individual beveled flagstones with subtle height & tone variation (Bastion/Hades look!)
    rng = random.Random(77)
    cols, rows = 11, 6
    tw, th = 1.32, 1.46
    for r in range(rows):
        for c in range(cols):
            tx = (c - (cols - 1) / 2.0) * tw
            ty = (r - (rows - 1) / 2.0) * th
            tz = rng.uniform(-0.025, 0.025)
            mat = m_stone_hi if (r + c) % 2 == 0 else m_stone_mid
            add_part(
                "cube",
                f"Tile_{r}_{c}",
                (tx, ty, tz),
                (tw * 0.465, th * 0.465, 0.055),
                mat,
                parent=arena_root,
                smooth=False,
                bevel=0.02,
            )

    # Center summoning ring (subtle bronze + deep violet rune glow)
    add_part("torus", "CenterRingOuter", (0.0, 0.0, 0.04), (1.70, 1.70, 0.18), m_bronze, parent=arena_root)
    add_part("torus", "CenterRingInner", (0.0, 0.0, 0.05), (1.35, 1.35, 0.10), m_rune, parent=arena_root)

    # Floating shattered basalt islands in the dark lava abyss around the arena
    for idx, (fx, fy, fz, fs) in enumerate([
        (-9.6, 2.2, -0.8, 0.90),
        (-9.2, -3.4, -1.0, 0.70),
        (9.5, -2.1, -0.7, 0.92),
        (9.1, 3.3, -0.9, 0.72),
        (0.5, 6.6, -0.85, 0.80),
        (-1.2, -6.5, -0.95, 0.75),
    ]):
        add_part("hex", f"Shard_{idx}", (fx, fy, fz), (fs, fs, 0.55), m_stone_dark, parent=arena_root, smooth=False, bevel=0.04)

    # Subtle warm under-glow point lights from lava
    for lx, ly in ((-5.5, -3.5), (5.5, 3.5)):
        ld = bpy.data.lights.new(f"LavaGlow_{lx}_{ly}", type="POINT")
        ld.energy = 60.0
        ld.color = (1.0, 0.25, 0.06)
        lo = bpy.data.objects.new(f"LavaGlow_{lx}_{ly}", ld)
        lo.location = (lx, ly, -0.7)
        bpy.context.scene.collection.objects.link(lo)

    bpy.context.scene.render.filepath = str(BG_PATH)
    bpy.ops.render.render(write_still=True)


def build_hero_rig() -> dict[str, bpy.types.Object]:
    """Stylized Hades-inspired warrior with flowing crimson cape, laurel crown, and cyan spirit blade."""
    root = bpy.data.objects.new("HeroRoot", None)
    bpy.context.scene.collection.objects.link(root)

    m_armor = make_mat("Armor", (0.08, 0.09, 0.15), roughness=0.38, metallic=0.55)
    m_cloak = make_mat("Cloak", (0.72, 0.07, 0.12), roughness=0.62)
    m_sash = make_mat("Sash", (0.85, 0.14, 0.16), roughness=0.55)
    m_gold = make_mat("Gold", (0.88, 0.60, 0.14), roughness=0.28, metallic=0.88)
    m_laurel = make_mat("Laurel", (0.95, 0.68, 0.16), roughness=0.25, metallic=0.75, emission=(0.95, 0.58, 0.10), emission_strength=0.45)
    m_skin = make_mat("Skin", (0.78, 0.66, 0.60), roughness=0.62)
    m_hair = make_mat("Hair", (0.04, 0.04, 0.07), roughness=0.55)
    m_blade = make_mat("Blade", (0.12, 0.72, 0.92), roughness=0.18, metallic=0.35, emission=(0.10, 0.75, 0.98), emission_strength=1.15)

    # Torso & crimson shoulder cloak draping clearly on camera-left
    body = add_part("cylinder", "Torso", (0.0, 0.0, 0.88), (0.28, 0.22, 0.38), m_armor, parent=root)
    add_part("torus", "Belt", (0.0, 0.0, 0.56), (0.27, 0.23, 0.14), m_gold, parent=root)
    cloak = add_part("cone", "Cloak", (-0.26, 0.24, 0.72), (0.56, 0.44, 0.70), m_cloak, rot_deg=(18.0, -24.0, 10.0), parent=root)
    add_part("cylinder", "Sash", (0.08, -0.14, 0.90), (0.31, 0.25, 0.12), m_sash, rot_deg=(15.0, 22.0, 0.0), parent=root)
    pauldron = add_part("sphere", "Pauldron", (-0.28, -0.06, 1.18), (0.22, 0.22, 0.17), m_gold, parent=root)

    # Head, spiky dark hair & golden laurel
    head = add_part("sphere", "Head", (0.0, 0.0, 1.44), (0.22, 0.22, 0.24), m_skin, parent=root)
    add_part("cone", "HairMain", (-0.06, 0.06, 1.62), (0.26, 0.26, 0.25), m_hair, rot_deg=(15.0, -18.0, 0.0), parent=root)
    add_part("cone", "HairSpike", (-0.18, 0.16, 1.64), (0.14, 0.14, 0.24), m_hair, rot_deg=(28.0, -35.0, 0.0), parent=root)
    add_part("torus", "Laurel", (0.0, 0.0, 1.54), (0.24, 0.24, 0.14), m_laurel, rot_deg=(12.0, -8.0, 0.0), parent=root)

    # Legs with gold greaves
    leg_l = add_part("cylinder", "LegL", (-0.13, 0.02, 0.30), (0.10, 0.10, 0.30), m_armor, parent=root)
    leg_r = add_part("cylinder", "LegR", (0.13, -0.02, 0.30), (0.10, 0.10, 0.30), m_armor, parent=root)

    # Weapon arm pivot
    weapon_pivot = bpy.data.objects.new("WeaponPivot", None)
    weapon_pivot.location = (0.34, -0.18, 0.96)
    weapon_pivot.parent = root
    bpy.context.scene.collection.objects.link(weapon_pivot)

    add_part("cylinder", "Hilt", (0.16, -0.16, 0.0), (0.05, 0.05, 0.22), m_gold, rot_deg=(90.0, 0.0, -45.0), parent=weapon_pivot)
    add_part("cube", "Guard", (0.26, -0.26, 0.0), (0.22, 0.06, 0.08), m_gold, rot_deg=(0.0, 0.0, -45.0), parent=weapon_pivot)
    add_part("cube", "Blade", (0.68, -0.68, 0.03), (0.07, 0.62, 0.11), m_blade, rot_deg=(0.0, 0.0, -45.0), parent=weapon_pivot, bevel=0.02)

    return {
        "root": root,
        "body": body,
        "cloak": cloak,
        "pauldron": pauldron,
        "head": head,
        "leg_l": leg_l,
        "leg_r": leg_r,
        "weapon": weapon_pivot,
    }


def build_sentinel_rig() -> dict[str, bpy.types.Object]:
    """Obsidian & bone skeletal sentinel with bronze shield and ember-edged halberd."""
    root = bpy.data.objects.new("SentinelRoot", None)
    bpy.context.scene.collection.objects.link(root)

    m_bone = make_mat("Bone", (0.76, 0.70, 0.58), roughness=0.62)
    m_dark = make_mat("DarkIron", (0.11, 0.09, 0.14), roughness=0.45, metallic=0.65)
    m_bronze = make_mat("Bronze", (0.58, 0.36, 0.14), roughness=0.35, metallic=0.8)
    m_ember = make_mat("Ember", (0.95, 0.22, 0.04), roughness=0.25, emission=(0.98, 0.24, 0.04), emission_strength=1.25)

    body = add_part("cube", "Torso", (0.0, 0.0, 0.88), (0.36, 0.26, 0.40), m_dark, parent=root, bevel=0.05)
    add_part("sphere", "Skull", (0.0, 0.0, 1.46), (0.23, 0.23, 0.25), m_bone, parent=root)
    add_part("sphere", "EyeL", (0.13, -0.17, 1.48), (0.05, 0.05, 0.05), m_ember, parent=root)
    add_part("sphere", "EyeR", (0.21, -0.08, 1.48), (0.05, 0.05, 0.05), m_ember, parent=root)
    add_part("cube", "Shield", (-0.34, -0.32, 0.84), (0.08, 0.32, 0.48), m_dark, rot_deg=(0.0, 0.0, 42.0), parent=root, bevel=0.03)
    add_part("cube", "ShieldRim", (-0.32, -0.30, 0.84), (0.09, 0.14, 0.34), m_bronze, rot_deg=(0.0, 0.0, 42.0), parent=root)
    add_part("cylinder", "LegL", (-0.15, 0.0, 0.28), (0.11, 0.11, 0.28), m_bone, parent=root)
    add_part("cylinder", "LegR", (0.15, 0.0, 0.28), (0.11, 0.11, 0.28), m_bone, parent=root)

    axe_pivot = bpy.data.objects.new("AxePivot", None)
    axe_pivot.location = (0.38, -0.12, 1.02)
    axe_pivot.parent = root
    bpy.context.scene.collection.objects.link(axe_pivot)
    add_part("cylinder", "AxeShaft", (0.25, -0.25, 0.0), (0.045, 0.045, 0.56), m_dark, rot_deg=(90.0, 0.0, -45.0), parent=axe_pivot)
    add_part("cube", "AxeBase", (0.52, -0.52, 0.05), (0.08, 0.20, 0.28), m_dark, rot_deg=(0.0, 0.0, -45.0), parent=axe_pivot)
    add_part("cube", "AxeEdge", (0.64, -0.64, 0.07), (0.06, 0.10, 0.32), m_ember, rot_deg=(0.0, 0.0, -45.0), parent=axe_pivot)

    return {"root": root, "body": body, "axe": axe_pivot}


def build_oracle_rig() -> dict[str, bpy.types.Object]:
    """Floating amethyst-robed oracle with gilded halo and deep violet crystal staff."""
    root = bpy.data.objects.new("OracleRoot", None)
    bpy.context.scene.collection.objects.link(root)

    m_robe = make_mat("Robe", (0.24, 0.08, 0.38), roughness=0.6)
    m_trim = make_mat("Trim", (0.84, 0.62, 0.20), roughness=0.3, metallic=0.82)
    m_orb = make_mat("ArcaneOrb", (0.68, 0.14, 0.92), roughness=0.15, emission=(0.72, 0.16, 0.98), emission_strength=1.35)

    robe = add_part("cone", "Robe", (0.0, 0.0, 0.85), (0.44, 0.44, 0.72), m_robe, parent=root)
    add_part("torus", "Collar", (0.0, 0.0, 1.24), (0.26, 0.26, 0.12), m_trim, parent=root)
    add_part("cone", "Hood", (0.0, 0.0, 1.54), (0.28, 0.28, 0.32), m_robe, parent=root)
    add_part("torus", "Halo", (-0.06, 0.06, 1.56), (0.34, 0.34, 0.12), m_trim, rot_deg=(72.0, -15.0, 0.0), parent=root)
    staff = add_part("cylinder", "Staff", (0.38, -0.14, 0.95), (0.04, 0.04, 0.75), m_trim, parent=root)
    orb = add_part("ico", "Orb", (0.38, -0.14, 1.76), (0.18, 0.18, 0.18), m_orb, parent=root, smooth=False)

    return {"root": root, "robe": robe, "staff": staff, "orb": orb}


def render_to(filename: str) -> str:
    out_path = OUT_DIR / filename
    bpy.context.scene.render.filepath = str(out_path)
    bpy.ops.render.render(write_still=True)
    return filename


def add_comic_outline_to_sprites() -> None:
    """Add a subtle 1px dark outline around all baked sprites for crisp Supergiant readability."""
    from PIL import Image

    for png in OUT_DIR.glob("*.png"):
        img = Image.open(png).convert("RGBA")
        w, h = img.size
        src = img.load()
        out = img.copy()
        dst = out.load()
        for y in range(1, h - 1):
            for x in range(1, w - 1):
                if src[x, y][3] < 24:
                    # Check 4-neighbors for opaque sprite edge
                    if (
                        src[x - 1, y][3] > 140
                        or src[x + 1, y][3] > 140
                        or src[x, y - 1][3] > 140
                        or src[x, y + 1][3] > 140
                    ):
                        dst[x, y] = (14, 10, 22, 225)
        out.save(png)


def bake_all() -> None:
    # 0. Bake full 3D isometric obsidian & lava arena background!
    bake_arena_background()

    graphs: list[dict] = []
    next_id = 1

    def add_graph(alias: str, filename: str, pivot: tuple[int, int]) -> int:
        nonlocal next_id
        gid = next_id
        next_id += 1
        graphs.append({
            "id": gid,
            "alias": alias,
            "image": filename,
            "control_points": [{"id": 0, "x": pivot[0], "y": pivot[1]}],
        })
        return gid

    # ---- 1. HERO SPRITES (96x96) ----
    clear_scene()
    setup_render(96, 96, samples=20)
    setup_iso_camera_and_lights(ortho_scale=3.1, target=(0.0, 0.0, 0.90))
    hero = build_hero_rig()

    for i, bob in enumerate((0.0, 0.05)):
        hero["root"].location = (0.0, 0.0, bob)
        hero["weapon"].rotation_euler = Euler((0.0, 0.0, math.radians(-16.0 + i * 6.0)), "XYZ")
        add_graph(f"hero_idle_{i}", render_to(f"hero_idle_{i}.png"), (48, 74))

    for i in range(4):
        phase = i * (math.tau / 4.0)
        hero["root"].location = (0.0, 0.0, abs(math.sin(phase)) * 0.09)
        hero["leg_l"].rotation_euler = Euler((math.sin(phase) * 0.65, 0.0, 0.0), "XYZ")
        hero["leg_r"].rotation_euler = Euler((-math.sin(phase) * 0.65, 0.0, 0.0), "XYZ")
        hero["weapon"].rotation_euler = Euler((0.0, 0.0, math.radians(-24.0 + math.sin(phase) * 16.0)), "XYZ")
        add_graph(f"hero_run_{i}", render_to(f"hero_run_{i}.png"), (48, 74))

    hero["leg_l"].rotation_euler = Euler((0.0, 0.0, 0.0), "XYZ")
    hero["leg_r"].rotation_euler = Euler((0.0, 0.0, 0.0), "XYZ")
    for i, (torso_z, weap_z, lean_y) in enumerate([(-28.0, -78.0, -0.05), (22.0, 38.0, 0.14), (36.0, 92.0, 0.08)]):
        hero["root"].location = (0.0, lean_y, 0.02)
        hero["root"].rotation_euler = Euler((0.0, 0.0, math.radians(torso_z)), "XYZ")
        hero["weapon"].rotation_euler = Euler((0.0, 0.0, math.radians(weap_z)), "XYZ")
        add_graph(f"hero_atk_{i}", render_to(f"hero_atk_{i}.png"), (48, 74))

    hero["root"].location = (0.0, 0.0, 0.14)
    hero["root"].rotation_euler = Euler((math.radians(22.0), 0.0, 0.0), "XYZ")
    hero["weapon"].rotation_euler = Euler((0.0, 0.0, math.radians(-62.0)), "XYZ")
    add_graph("hero_dash", render_to("hero_dash.png"), (48, 74))

    # ---- 2. SENTINEL ENEMY ----
    clear_scene()
    setup_render(96, 96, samples=20)
    setup_iso_camera_and_lights(ortho_scale=3.2, target=(0.0, 0.0, 0.92))
    sent = build_sentinel_rig()

    sent["axe"].rotation_euler = Euler((0.0, 0.0, math.radians(-12.0)), "XYZ")
    add_graph("sentinel_idle", render_to("sentinel_idle.png"), (48, 74))

    sent["axe"].rotation_euler = Euler((math.radians(-58.0), 0.0, math.radians(-42.0)), "XYZ")
    add_graph("sentinel_windup", render_to("sentinel_windup.png"), (48, 74))

    sent["axe"].rotation_euler = Euler((math.radians(48.0), 0.0, math.radians(48.0)), "XYZ")
    add_graph("sentinel_strike", render_to("sentinel_strike.png"), (48, 74))

    # ---- 3. ORACLE ENEMY ----
    clear_scene()
    setup_render(96, 96, samples=20)
    setup_iso_camera_and_lights(ortho_scale=3.2, target=(0.0, 0.0, 1.0))
    ora = build_oracle_rig()

    ora["root"].location = (0.0, 0.0, 0.08)
    add_graph("oracle_idle", render_to("oracle_idle.png"), (48, 76))

    ora["root"].location = (0.0, 0.0, 0.22)
    ora["orb"].scale = (0.25, 0.25, 0.25)
    add_graph("oracle_cast", render_to("oracle_cast.png"), (48, 76))

    # ---- 4. ENVIRONMENT PROPS ----
    # Broken Marble Pillar
    clear_scene()
    setup_render(96, 112, samples=20)
    setup_iso_camera_and_lights(ortho_scale=3.4, target=(0.0, 0.0, 1.1))
    m_stone = make_mat("Stone", (0.16, 0.15, 0.22), roughness=0.72)
    m_gold = make_mat("GoldProp", (0.82, 0.58, 0.16), roughness=0.3, metallic=0.85)
    add_part("oct", "PillarBase", (0.0, 0.0, 0.22), (0.62, 0.62, 0.22), m_stone, smooth=False)
    add_part("cylinder", "PillarShaft", (0.0, 0.0, 1.15), (0.42, 0.42, 0.88), m_stone)
    add_part("torus", "PillarRing", (0.0, 0.0, 0.46), (0.46, 0.46, 0.14), m_gold)
    add_part("torus", "PillarRingTop", (0.0, 0.0, 1.72), (0.45, 0.45, 0.12), m_gold)
    add_graph("prop_pillar", render_to("prop_pillar.png"), (48, 92))

    # Iron & Ember Brazier (rich orange-red flame, no white blow-out)
    clear_scene()
    setup_render(72, 72, samples=20)
    setup_iso_camera_and_lights(ortho_scale=2.5, target=(0.0, 0.0, 0.65))
    m_iron = make_mat("Iron", (0.12, 0.11, 0.16), roughness=0.48, metallic=0.75)
    m_fire_outer = make_mat("FireOuter", (0.95, 0.22, 0.03), roughness=0.3, emission=(0.98, 0.25, 0.03), emission_strength=1.4)
    m_fire_core = make_mat("FireCore", (1.0, 0.62, 0.10), roughness=0.2, emission=(1.0, 0.62, 0.10), emission_strength=1.5)
    add_part("oct", "Bowl", (0.0, 0.0, 0.42), (0.44, 0.44, 0.26), m_iron, smooth=False)
    add_part("cone", "FlameOuter", (0.0, 0.0, 0.90), (0.30, 0.30, 0.44), m_fire_outer)
    add_part("cone", "FlameCore", (0.0, 0.0, 0.82), (0.16, 0.16, 0.28), m_fire_core)
    add_graph("prop_brazier", render_to("prop_brazier.png"), (36, 56))

    # Boon Altar: dark sculpted marble pedestal + rich golden-amber faceted crystal + floating rings (NO white clipping!)
    clear_scene()
    setup_render(96, 96, samples=24)
    setup_iso_camera_and_lights(ortho_scale=3.0, target=(0.0, 0.0, 0.95))
    m_marble = make_mat("DarkMarble", (0.14, 0.12, 0.20), roughness=0.45)
    m_gold_trim = make_mat("AltarGold", (0.88, 0.62, 0.14), roughness=0.25, metallic=0.88)
    m_boon_crystal = make_mat("BoonCrystal", (0.95, 0.52, 0.06), roughness=0.15, metallic=0.15, emission=(0.98, 0.56, 0.08), emission_strength=1.05)
    add_part("oct", "PedestalBase", (0.0, 0.0, 0.18), (0.64, 0.64, 0.18), m_marble, smooth=False)
    add_part("oct", "PedestalMid", (0.0, 0.0, 0.44), (0.46, 0.46, 0.24), m_marble, smooth=False)
    add_part("torus", "PedestalRing", (0.0, 0.0, 0.66), (0.50, 0.50, 0.14), m_gold_trim)
    add_part("cone", "CrystalTop", (0.0, 0.0, 1.38), (0.28, 0.28, 0.36), m_boon_crystal, smooth=False)
    add_part("cone", "CrystalBot", (0.0, 0.0, 1.02), (0.28, 0.28, 0.36), m_boon_crystal, rot_deg=(180.0, 0.0, 0.0), smooth=False)
    add_part("torus", "OrbitRing", (0.0, 0.0, 1.20), (0.52, 0.52, 0.09), m_gold_trim, rot_deg=(58.0, 22.0, 0.0))
    add_graph("prop_altar", render_to("prop_altar.png"), (48, 78))

    # Cast Orb projectile (saturated cyan)
    clear_scene()
    setup_render(36, 36, samples=16)
    setup_iso_camera_and_lights(ortho_scale=1.6, target=(0.0, 0.0, 0.5))
    m_cast = make_mat("CastOrb", (0.10, 0.78, 0.96), roughness=0.15, emission=(0.12, 0.80, 1.0), emission_strength=1.25)
    add_part("ico", "Orb", (0.0, 0.0, 0.5), (0.34, 0.34, 0.34), m_cast, smooth=False)
    add_graph("fx_cast_orb", render_to("fx_cast_orb.png"), (18, 18))

    # Enemy Orb projectile (saturated magenta-violet)
    clear_scene()
    setup_render(36, 36, samples=16)
    setup_iso_camera_and_lights(ortho_scale=1.6, target=(0.0, 0.0, 0.5))
    m_e_orb = make_mat("EnemyOrb", (0.92, 0.14, 0.62), roughness=0.15, emission=(0.96, 0.16, 0.68), emission_strength=1.25)
    add_part("ico", "EOrb", (0.0, 0.0, 0.5), (0.32, 0.32, 0.32), m_e_orb, smooth=False)
    add_graph("fx_enemy_orb", render_to("fx_enemy_orb.png"), (18, 18))

    # Add crisp 1px dark outline to sprites if Pillow is available inside Blender or skip silently
    try:
        add_comic_outline_to_sprites()
    except ImportError:
        pass

    atlas = {
        "name": "styx_sprites",
        "graphs": graphs,
        "animations": {
            "hero_idle": {"frames": ["hero_idle_0", "hero_idle_1"], "fps": 3.5, "loop": True},
            "hero_run": {
                "frames": ["hero_run_0", "hero_run_1", "hero_run_2", "hero_run_3"],
                "fps": 11.0,
                "loop": True,
                "events": {"1": "step", "3": "step"},
            },
            "hero_attack": {
                "frames": ["hero_atk_0", "hero_atk_1", "hero_atk_2"],
                "fps": 16.0,
                "loop": False,
                "events": {"0": "windup", "1": "hitbox_on", "2": "hitbox_off"},
            },
            "hero_dash": {"frames": ["hero_dash"], "fps": 12.0, "loop": False},
            "sentinel_idle": {"frames": ["sentinel_idle"], "fps": 4.0, "loop": True},
            "sentinel_attack": {
                "frames": ["sentinel_windup", "sentinel_strike"],
                "fps": 6.0,
                "loop": False,
                "events": {"1": "strike"},
            },
            "oracle_idle": {"frames": ["oracle_idle"], "fps": 4.0, "loop": True},
            "oracle_cast": {"frames": ["oracle_cast"], "fps": 6.0, "loop": False},
        },
    }
    (OUT_DIR / "atlas.json").write_text(json.dumps(atlas, indent=2), encoding="utf-8")
    print(f"[blender_bake_assets] Baked 3D arena + {len(graphs)} denoised sprites into {OUT_DIR}")


if __name__ == "__main__":
    bake_all()
