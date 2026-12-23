#!/usr/bin/env python3
"""Procedural pixel-art PNG, retro WAV SFX & binary glTF (.glb) asset generator for Divyr example games.

Uses only Python standard library (`zlib`, `struct`, `json`, `wave`, `math`, `random`)
to emit RGBA PNG sprites, 16-bit PCM mono WAV sound effects, and glTF 2.0 binary `.glb`
models/levels for `shmup_demo`, `platformer_demo`, `platformer_25d_demo`, and `dungeon_3d_demo`.
"""

from __future__ import annotations

import json
import math
import random
import struct
import wave
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent


def write_png(path: Path, width: int, height: int, rgba_rows: list[bytes]) -> None:
    """Write an RGBA PNG file from raw row bytes (each row = width * 4 bytes)."""
    path.parent.mkdir(parents=True, exist_ok=True)
    raw = b"".join(b"\x00" + row for row in rgba_rows)

    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(raw, level=9))
        + chunk(b"IEND", b"")
    )
    path.write_bytes(png)


def render_grid(
    grid: list[str], palette: dict[str, tuple[int, int, int, int]]
) -> tuple[int, int, list[bytes]]:
    """Convert an ASCII pixel-art grid + RGBA palette into PNG row buffers."""
    height = len(grid)
    width = len(grid[0])
    rows: list[bytes] = []
    for row_str in grid:
        assert len(row_str) == width, f"Row width mismatch: {len(row_str)} != {width}"
        buf = bytearray()
        for ch in row_str:
            r, g, b, a = palette[ch]
            buf.extend((r, g, b, a))
        rows.append(bytes(buf))
    return width, height, rows


def save_sprite(
    path: Path, grid: list[str], palette: dict[str, tuple[int, int, int, int]]
) -> None:
    w, h, rows = render_grid(grid, palette)
    write_png(path, w, h, rows)


# ============================================================================
# SHMUP DEMO SPRITES
# ============================================================================

SHMUP_PALETTE: dict[str, tuple[int, int, int, int]] = {
    ".": (0, 0, 0, 0),
    "W": (245, 250, 255, 255),  # pure white highlight
    "C": (80, 225, 255, 255),   # bright cyan
    "B": (40, 125, 230, 255),   # cobalt blue
    "D": (20, 55, 130, 255),    # deep navy
    "G": (140, 160, 185, 255),  # metallic gray
    "R": (240, 55, 70, 255),    # crimson red
    "K": (135, 20, 40, 255),    # dark red
    "O": (255, 145, 40, 255),   # bright orange
    "Y": (255, 230, 75, 255),   # bright yellow
    "P": (195, 65, 230, 255),   # magenta/purple
    "V": (105, 25, 145, 255),   # deep violet
    "E": (70, 240, 140, 255),   # emerald green
    "S": (80, 225, 255, 110),   # translucent shield cyan
    "T": (200, 245, 255, 180),  # translucent bright star
}


def generate_shmup_sprites() -> None:
    out = ROOT / "shmup_demo" / "assets" / "sprites.dfpg"

    # 1. Player ship (16x16) - control point 1 = (8, 1) nose gun, 2=(3,9), 3=(12,9)
    player_ship = [
        ".......WW.......",
        "......WCCW......",
        "......WCCW......",
        ".....WBCCBW.....",
        ".....WBWWBW.....",
        "....WBBCCBBW....",
        "....DBBWWBBD....",
        "...DBBCCCCBBD...",
        "..DBBBWWWWBBBD..",
        ".DRBBBBBBBBBBBD.",
        ".DRBBDDWWDDDBRD.",
        ".D.DBBDDDDDBB.D.",
        "...DBB.OO.BBD...",
        "...DD..YY..DD...",
        ".......OO.......",
        ".......RR.......",
    ]
    save_sprite(out / "player_ship.png", player_ship, SHMUP_PALETTE)

    # 2. Player ship banked left (16x16)
    player_left = [
        "......WW........",
        ".....WCCW.......",
        ".....WCCW.......",
        "....WBCCBW......",
        "....WBWWBW......",
        "...WBBCCBBW.....",
        "...DBBWWBBD.....",
        "..DBBCCCCBBD....",
        ".DBBBWWWWBBBD...",
        ".DRBBBBBBBBBD...",
        ".D.DBBDDWWDBRD..",
        "...DBBDDDDDBB...",
        "....DB.OO.BBD...",
        "....D..YY..DD...",
        ".......OO.......",
        "................",
    ]
    save_sprite(out / "player_left.png", player_left, SHMUP_PALETTE)

    # 3. Player ship banked right (16x16)
    player_right = [row[::-1] for row in player_left]
    save_sprite(out / "player_right.png", player_right, SHMUP_PALETTE)

    # 10. Player laser (4x10)
    player_laser = [
        ".WW.",
        "WCCW",
        "WCCW",
        "WCCW",
        "WCCW",
        "WCCW",
        "BCCB",
        "BCCB",
        ".BB.",
        ".DD.",
    ]
    save_sprite(out / "player_laser.png", player_laser, SHMUP_PALETTE)

    # 20. Enemy scout (14x14) - facing down, gun at (7, 13)
    enemy_scout = [
        "....KK..KK....",
        "...KRRKKRRK...",
        "..KRRRRRRRRK..",
        ".KRROOYYOORRK.",
        ".KRRROYYORRRK.",
        "KKRRRRRRRRRRKK",
        "KRRKKRRRRKKRRK",
        ".KK.KRRRRK.KK.",
        "....KROORK....",
        "....KRYYRK....",
        ".....KRRK.....",
        ".....KOO K....".replace(" ", ""),
        "......YY......",
        "......OO......",
    ]
    # fix line 11 length
    enemy_scout[11] = ".....KOOK....."
    save_sprite(out / "enemy_scout.png", enemy_scout, SHMUP_PALETTE)

    # 21. Enemy heavy cruiser (22x18) - twin guns at (4, 17) and (17, 17)
    enemy_heavy = [
        "......VVVVVVVVVV......",
        "....VVPPPPPPPPPPVV....",
        "...VPPPPPWWWWPPPPPV...",
        "..VPPPPWCCCCCCWPPPPV..",
        ".VPPPPWCCWWWWCCWPPPPV.",
        "VVPPPPWCCCCCCCCWPPPPVV",
        "VPPPPPPWWWWWWWWPPPPPPV",
        "VPPVVPPPPPPPPPPPPVPPPV",
        "VPPVVPPVVPPPPVVPPVVPPV",
        "VPPVVPPVVPPPPVVPPVVPPV",
        ".VPVVVVVPPPPPPVVVVVPV.",
        "..VV.VVVPPYYPPVVV.VV..",
        ".....VVVPOYYOPVVV.....",
        "....VRRVVPOOPVVRRV....",
        "....VRRVV.VV.VVRRV....",
        "....VOOV......VOOV....",
        ".....YY........YY.....",
        ".....OO........OO.....",
    ]
    save_sprite(out / "enemy_heavy.png", enemy_heavy, SHMUP_PALETTE)

    # 25. Enemy bullet (6x6)
    enemy_bullet = [
        ".RRRR.",
        "ROYYOR",
        "RYWWYR",
        "RYWWYR",
        "ROYYOR",
        ".RRRR.",
    ]
    save_sprite(out / "enemy_bullet.png", enemy_bullet, SHMUP_PALETTE)

    # 30-33. Explosion frames (16x16)
    exp1 = [
        "................",
        "................",
        "................",
        "................",
        "......OOOO......",
        ".....OYYYYO.....",
        "....OYWWWWYO....",
        "....OYWWWWYO....",
        "....OYWWWWYO....",
        "....OYWWWWYO....",
        ".....OYYYYO.....",
        "......OOOO......",
        "................",
        "................",
        "................",
        "................",
    ]
    exp2 = [
        "................",
        "......RR........",
        "....RROOOR......",
        "...ROOYYYYOR....",
        "..ROYYWWWWYOR...",
        ".ROYYWWWWWWYOR..",
        ".ROYWWWWWWWWYR..",
        "RROYWWWWWWWWORR.",
        "RROYWWWWWWWWORR.",
        ".ROYWWWWWWWWYR..",
        ".ROYYWWWWWWYOR..",
        "..ROYYWWWWYOR...",
        "...ROOYYYYOR....",
        "....RROOORR.....",
        ".......RR.......",
        "................",
    ]
    exp3 = [
        "....RR....RR....",
        "..RROOR..ROORR..",
        ".ROOYYORROYYOOR.",
        ".ROYYYYOOYYYYOR.",
        "RROYYWWYYWWYYORR",
        "ROOYWWWWWWWWYOOR",
        "ROYYWW.WW.WWYYOR",
        ".OYYW..OO..WYYO.",
        ".OYYW..OO..WYYO.",
        "ROYYWW.WW.WWYYOR",
        "ROOYWWWWWWWWYOOR",
        "RROYYWWYYWWYYORR",
        ".ROYYYYOOYYYYOR.",
        ".ROOYYORROYYOOR.",
        "..RROOR..ROORR..",
        "....RR....RR....",
    ]
    exp4 = [
        "..KK........KK..",
        ".KRK...KK...KRK.",
        "..K...KRRK...K..",
        ".....KROORK.....",
        ".KK..KR..RK..KK.",
        "KRRK..K..K..KRRK",
        "KR.K........K.RK",
        ".KK..........KK.",
        ".KK..........KK.",
        "KR.K........K.RK",
        "KRRK..K..K..KRRK",
        ".KK..KR..RK..KK.",
        ".....KROORK.....",
        "..K...KRRK...K..",
        ".KRK...KK...KRK.",
        "..KK........KK..",
    ]
    save_sprite(out / "explosion_1.png", exp1, SHMUP_PALETTE)
    save_sprite(out / "explosion_2.png", exp2, SHMUP_PALETTE)
    save_sprite(out / "explosion_3.png", exp3, SHMUP_PALETTE)
    save_sprite(out / "explosion_4.png", exp4, SHMUP_PALETTE)

    # 40. Powerup (12x12)
    powerup = [
        "....YYYY....",
        "..YYWWWWYY..",
        ".YWWOOOOOWY.",
        ".YWOOYYOOWY.",
        "YWOYWWWWYOWY",
        "YWOYWOOYWOWY",
        "YWOYWWWWYOWY",
        "YWOYWO..YOWY",
        ".YWOWO.OOWY.",
        ".YWWOOOOOWY.",
        "..YYWWWWYY..",
        "....YYYY....",
    ]
    save_sprite(out / "powerup.png", powerup, SHMUP_PALETTE)

    # 50. Star small (2x2)
    star_small = [
        "TT",
        "TT",
    ]
    save_sprite(out / "star_small.png", star_small, SHMUP_PALETTE)

    # 51. Star bright (4x4)
    star_bright = [
        ".TT.",
        "TWW T".replace(" ", ""),
        "TWWT",
        ".TT.",
    ]
    save_sprite(out / "star_bright.png", star_bright, SHMUP_PALETTE)


# ============================================================================
# PLATFORMER DEMO SPRITES
# ============================================================================

PLAT_PALETTE: dict[str, tuple[int, int, int, int]] = {
    ".": (0, 0, 0, 0),
    "K": (25, 25, 38, 255),     # dark outline
    "W": (248, 250, 255, 255),  # white
    "S": (255, 210, 170, 255),  # skin peach
    "H": (125, 65, 35, 255),    # hair/boots brown
    "G": (55, 190, 95, 255),    # emerald green
    "g": (30, 130, 65, 255),    # dark green
    "L": (125, 235, 120, 255),  # light grass green
    "R": (235, 65, 75, 255),    # scarf / flag red
    "r": (165, 35, 45, 255),    # dark red
    "D": (135, 85, 50, 255),    # dirt brown
    "d": (95, 55, 30, 255),     # dark dirt
    "T": (185, 115, 70, 255),   # terracotta brick
    "t": (140, 75, 45, 255),    # terracotta dark
    "Y": (255, 220, 65, 255),   # gold yellow
    "O": (230, 155, 35, 255),   # gold shadow
    "P": (185, 75, 225, 255),   # slime purple
    "p": (125, 40, 165, 255),   # slime dark purple
    "C": (165, 225, 255, 255),  # light sky / cloud highlight
    "c": (225, 242, 255, 255),  # cloud body
    "M": (70, 115, 150, 255),   # distant hill blue-green
    "m": (50, 85, 120, 255),    # distant hill shadow
    "A": (175, 185, 200, 255),  # steel light
    "a": (100, 110, 125, 255),  # steel dark
}


def generate_platformer_sprites() -> None:
    out = ROOT / "platformer_demo" / "assets" / "platformer.dfpg"

    # 1. Hero idle (16x16) - cp0=(8,8), cp1=(8,15) feet, cp2=(8,1) head
    hero_idle = [
        ".....KKKKKK.....",
        "....KHHHHHHK....",
        "...KHHHHHHHHK...",
        "...KHSSSSSSHK...",
        "...KSSKSSKSSK...",
        "...KSSSSSSSSK...",
        "....KRRRRRRK....",
        "...KRGGGGGGK....",
        "...KGGGGGGGGK...",
        "...KGGgGGgGGK...",
        "....KGGGGGGK....",
        "....KggKKggK....",
        "....Kgg..ggK....",
        "....KHH..HHK....",
        "...KHHH..HHHK...",
        "...KKKK..KKKK...",
    ]
    save_sprite(out / "hero_idle.png", hero_idle, PLAT_PALETTE)

    # 2. Hero run 1 (16x16)
    hero_run1 = [
        ".....KKKKKK.....",
        "....KHHHHHHK....",
        "...KHHHHHHHHK...",
        "...KHSSSSSSHK...",
        "...KSSKSSKSSK...",
        "...KSSSSSSSSK...",
        "..KKRRRRRRRK....",
        ".KRRGGGGGGGK....",
        "..KKGGGGGGGGK...",
        "....KGGGGGGK....",
        "....KggKKggK....",
        "...Kgg....ggK...",
        "..KHH......HHK..",
        "..KKK......KKK..",
        "................",
        "................",
    ]
    save_sprite(out / "hero_run1.png", hero_run1, PLAT_PALETTE)

    # 3. Hero run 2 (16x16)
    hero_run2 = [
        "................",
        ".....KKKKKK.....",
        "....KHHHHHHK....",
        "...KHHHHHHHHK...",
        "...KHSSSSSSHK...",
        "...KSSKSSKSSK...",
        "...KSSSSSSSSK...",
        "...KRRRRRRRK....",
        "..KRGGGGGGGGK...",
        "...KGGGGGGGGK...",
        "....KGGGGGGK....",
        ".....KggKKggK...",
        ".....KHHKHHK....",
        ".....KHH.KHHK...",
        ".....KKK..KKK...",
        "................",
    ]
    save_sprite(out / "hero_run2.png", hero_run2, PLAT_PALETTE)

    # 4. Hero jump (16x16)
    hero_jump = [
        ".....KKKKKK.....",
        "....KHHHHHHK....",
        "...KHHHHHHHHK...",
        "...KHSSSSSSHK...",
        "...KSSKSSKSSK...",
        "...KSSSSSSSSK...",
        "..KKRRRRRRRK.KK.",
        ".KRRGGGGGGGGKGGK",
        "..KKGGGGGGGGKKK.",
        "....KGGGGGGK....",
        "...KggKKKKggK...",
        "..KHHK....KHHK..",
        "..KKK......KKK..",
        "................",
        "................",
        "................",
    ]
    save_sprite(out / "hero_jump.png", hero_jump, PLAT_PALETTE)

    # 10. Grass top tile (16x16)
    tile_grass = [
        "LLLLLLLLLLLLLLLL",
        "LGLGLLGLGLLGLGLL",
        "GGGGGGGGGGGGGGGG",
        "GgGGgGGGgGGgGGGg",
        "gDggDDggDDggDDgg",
        "DDDDDDDDDDDDDDDD",
        "DDdDDDDDdDDDDdDD",
        "DDDDDDDDDDDDDDDD",
        "DDDDdDDDDDDdDDDD",
        "DDDDDDDDDDDDDDDD",
        "DdDDDDDDdDDDDDDD",
        "DDDDDDDDDDDDdDDD",
        "DDDDdDDDDDDDDDDD",
        "DDDDDDDDdDDDDdDD",
        "DDdDDDDDDDDDDDDD",
        "dddddddddddddddd",
    ]
    save_sprite(out / "tile_grass.png", tile_grass, PLAT_PALETTE)

    # 11. Dirt fill tile (16x16)
    tile_dirt = [
        "DDDDDDDDDDDDDDDD",
        "DDdDDDDDdDDDDdDD",
        "DDDDDDDDDDDDDDDD",
        "DDDDdDDDDDDdDDDD",
        "DDDDDDDDDDDDDDDD",
        "DdDDDDDDdDDDDDDD",
        "DDDDDDDDDDDDdDDD",
        "DDDDdDDDDDDDDDDD",
        "DDDDDDDDdDDDDdDD",
        "DDdDDDDDDDDDDDDD",
        "DDDDDDdDDDDDdDDD",
        "DDDDDDDDDDDDDDDD",
        "DdDDDDDDdDDDDDDD",
        "DDDDDDDDDDDDdDDD",
        "DDDDdDDDDDDDDDDD",
        "dddddddddddddddd",
    ]
    save_sprite(out / "tile_dirt.png", tile_dirt, PLAT_PALETTE)

    # 12. Brick platform tile (16x16)
    tile_brick = [
        "KKKKKKKKKKKKKKKK",
        "KTTTTTTKKTTTTTTK",
        "KTtTTTTKKTtTTTTK",
        "KTTTTTTKKTTTTTTK",
        "KttttttKKttttttK",
        "KKKKKKKKKKKKKKKK",
        "KTTTKKTTTTTTKKTK",
        "KTTTKKTtTTTTKKTK",
        "KTTTKKTTTTTTKKTK",
        "KtttKKttttttKKtK",
        "KKKKKKKKKKKKKKKK",
        "KTTTTTTKKTTTTTTK",
        "KTtTTTTKKTtTTTTK",
        "KTTTTTTKKTTTTTTK",
        "KttttttKKttttttK",
        "KKKKKKKKKKKKKKKK",
    ]
    save_sprite(out / "tile_brick.png", tile_brick, PLAT_PALETTE)

    # 13. Cloud tile (16x16)
    tile_cloud = [
        "................",
        "................",
        ".....WWWWWW.....",
        "...WWccccccWW...",
        "..WccccccccccW..",
        ".WccccccccccccW.",
        "WccccccccccccccW",
        "WccccccccccccccW",
        "WCCccccccccccCCW",
        ".CCCCCCCCCCCCCC.",
        "..CCCCCCCCCCCC..",
        "................",
        "................",
        "................",
        "................",
        "................",
    ]
    save_sprite(out / "tile_cloud.png", tile_cloud, PLAT_PALETTE)

    # 14. Distant hill tile (16x16)
    tile_hill = [
        ".......MM.......",
        "......MMMM......",
        ".....MMMMmM.....",
        "....MMMMMmmM....",
        "...MMMMMMmmmM...",
        "..MMMMMMMmmmmM..",
        ".MMMMMMMMmmmmmM.",
        "MMMMMMMMMmmmmmmM",
        "MMMMMMMMMmmmmmmM",
        "MMMMMMMMMmmmmmmM",
        "MMMMMMMMMmmmmmmM",
        "MMMMMMMMMmmmmmmM",
        "MMMMMMMMMmmmmmmM",
        "MMMMMMMMMmmmmmmM",
        "MMMMMMMMMmmmmmmM",
        "mmmmmmmmmmmmmmmm",
    ]
    save_sprite(out / "tile_hill.png", tile_hill, PLAT_PALETTE)

    # 15. Spike hazard tile (16x16)
    tile_spike = [
        "................",
        "................",
        "................",
        "................",
        "................",
        "................",
        "...K........K...",
        "..KAK......KAK..",
        "..KAaK....KAaK..",
        ".KWAaK....KWAaK.",
        ".KWAAaK..KWAAaK.",
        ".KWAAaK..KWAAaK.",
        "KWWAAAaKKWWAAAaK",
        "KWWAAAaKKWWAAAaK",
        "KaaaaaaKKaaaaaaK",
        "KKKKKKKKKKKKKKKK",
    ]
    save_sprite(out / "tile_spike.png", tile_spike, PLAT_PALETTE)

    # 20. Coin frame 1 (12x12)
    coin1 = [
        "...KKKKKK...",
        "..KYYYYYYK..",
        ".KYYWWWWYYK.",
        ".KYWYYYYOYK.",
        "KYWYOOYYOOYK",
        "KYWYO.YYOOYK",
        "KYWYO.YYOOYK",
        "KYWYOOYYOOYK",
        ".KYWYYYYOYK.",
        ".KYYOOOOYYK.",
        "..KOOOOOOK..",
        "...KKKKKK...",
    ]
    # fix coin1 inner transparent dot -> Y
    coin1[5] = "KYWYOOYYOOYK"
    coin1[6] = "KYWYOOYYOOYK"
    save_sprite(out / "coin_1.png", coin1, PLAT_PALETTE)

    # 21. Coin frame 2 (narrow spin, 12x12)
    coin2 = [
        "....KKKK....",
        "...KYYYYK...",
        "...KYWWYK...",
        "...KYWYYK...",
        "...KYWOYK...",
        "...KYWOYK...",
        "...KYWOYK...",
        "...KYWOYK...",
        "...KYWYYK...",
        "...KYOOYK...",
        "...KOOOOK...",
        "....KKKK....",
    ]
    save_sprite(out / "coin_2.png", coin2, PLAT_PALETTE)

    # 30. Slime enemy frame 1 (14x12) - cp0=(7,6), cp1=(7,11) feet
    slime1 = [
        "....KKKKKK....",
        "..KKPPPPPPKK..",
        ".KPPWWPPPPPPK.",
        ".KPWPPPPPPPPK.",
        "KPPPPPPPPPPPPK",
        "KPPKWKPPKWKPPK",
        "KPPKKKPPKKKPPK",
        "KPPPPPPPPPPPPK",
        "KPppppppppppPK",
        "KppppppppppppK",
        ".KppppppppppK.",
        "..KKKKKKKKKK..",
    ]
    save_sprite(out / "slime_1.png", slime1, PLAT_PALETTE)

    # 31. Slime enemy frame 2 (squished bounce, 14x12)
    slime2 = [
        "..............",
        "..............",
        "...KKKKKKKK...",
        ".KKPPPPPPPPKK.",
        "KPPWWPPPPPPPPK",
        "KPPKWKPPKWKPPK",
        "KPPKKKPPKKKPPK",
        "KPPPPPPPPPPPPK",
        "KPPppppppppPPK",
        "KppppppppppppK",
        "KppppppppppppK",
        ".KKKKKKKKKKKK.",
    ]
    save_sprite(out / "slime_2.png", slime2, PLAT_PALETTE)

    # 40. Goal flag frame 1 (16x24)
    flag1 = [
        "..KK............",
        ".KYYK...........",
        "..KKRRRRRRRR....",
        "..KAKRRRRRRRRR..",
        "..KAKRRWWWRRRR..",
        "..KAKRRRRRRRRR..",
        "..KAKrrrrrrrr...",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        ".KAAAK..........",
        "KAAAAAK.........",
        "KKKKKKK.........",
    ]
    save_sprite(out / "flag_1.png", flag1, PLAT_PALETTE)

    # 41. Goal flag frame 2 (waving)
    flag2 = [
        "..KK............",
        ".KYYK...........",
        "..KKRRRR........",
        "..KAKRRRRRRRRR..",
        "..KAKRRRRWWWRRR.",
        "..KAKRRRRRRRR...",
        "..KAKrrrrr......",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        "..KAK...........",
        ".KAAAK..........",
        "KAAAAAK.........",
        "KKKKKKK.........",
    ]
    save_sprite(out / "flag_2.png", flag2, PLAT_PALETTE)

    # 50. Sparkle particle (8x8)
    sparkle = [
        "...YY...",
        "...YY...",
        "..YWWY..",
        "YYWWWWYY",
        "YYWWWWYY",
        "..YWWY..",
        "...YY...",
        "...YY...",
    ]
    save_sprite(out / "sparkle.png", sparkle, PLAT_PALETTE)


# ============================================================================
# RETRO SFX SYNTHESIZER (16-bit PCM Mono WAV, 44100 Hz)
# ============================================================================

SAMPLE_RATE = 44100


def write_wav(path: Path, samples: list[float], sample_rate: int = SAMPLE_RATE) -> None:
    """Write normalized float samples (-1.0..1.0) to a 16-bit PCM mono WAV file."""
    path.parent.mkdir(parents=True, exist_ok=True)
    pcm = bytearray()
    for s in samples:
        clamped = max(-1.0, min(1.0, s))
        pcm.extend(struct.pack("<h", int(clamped * 32767)))
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(sample_rate)
        wf.writeframes(bytes(pcm))


def _osc_square(phase: float, duty: float = 0.5) -> float:
    return 1.0 if (phase % 1.0) < duty else -1.0


def _osc_triangle(phase: float) -> float:
    p = phase % 1.0
    return 4.0 * abs(p - 0.5) - 1.0


def _osc_saw(phase: float) -> float:
    return 2.0 * (phase % 1.0) - 1.0


def _env_ad(i: int, n: int, attack_ratio: float = 0.03, decay_power: float = 1.6) -> float:
    t = i / max(1, n - 1)
    if t < attack_ratio:
        return t / max(1e-6, attack_ratio)
    decay_t = (t - attack_ratio) / max(1e-6, 1.0 - attack_ratio)
    return max(0.0, (1.0 - decay_t) ** decay_power)


def synth_sweep(
    duration: float,
    f_start: float,
    f_end: float,
    wave_type: str = "square",
    volume: float = 0.55,
    duty: float = 0.5,
    decay_power: float = 1.5,
    vibrato_hz: float = 0.0,
    vibrato_depth: float = 0.0,
) -> list[float]:
    n = max(1, int(duration * SAMPLE_RATE))
    phase = 0.0
    out: list[float] = []
    for i in range(n):
        t = i / n
        freq = f_start + (f_end - f_start) * t
        if vibrato_hz > 0.0:
            freq += math.sin(math.tau * vibrato_hz * (i / SAMPLE_RATE)) * vibrato_depth
        phase += max(20.0, freq) / SAMPLE_RATE
        if wave_type == "square":
            val = _osc_square(phase, duty)
        elif wave_type == "triangle":
            val = _osc_triangle(phase)
        elif wave_type == "saw":
            val = _osc_saw(phase)
        else:
            val = math.sin(math.tau * phase)
        out.append(val * _env_ad(i, n, attack_ratio=0.02, decay_power=decay_power) * volume)
    return out


def synth_arpeggio(
    notes: list[tuple[float, float]],
    wave_type: str = "square",
    volume: float = 0.5,
    duty: float = 0.25,
    harmonic: bool = False,
) -> list[float]:
    out: list[float] = []
    phase = 0.0
    phase2 = 0.0
    for freq, dur in notes:
        n = max(1, int(dur * SAMPLE_RATE))
        for i in range(n):
            phase += freq / SAMPLE_RATE
            phase2 += (freq * 0.5) / SAMPLE_RATE
            if wave_type == "square":
                val = _osc_square(phase, duty)
            elif wave_type == "triangle":
                val = _osc_triangle(phase)
            else:
                val = math.sin(math.tau * phase)
            if harmonic:
                val = 0.72 * val + 0.28 * _osc_triangle(phase2)
            env = _env_ad(i, n, attack_ratio=0.03, decay_power=0.8)
            out.append(val * env * volume)
    return out


def synth_explosion(duration: float = 0.34, volume: float = 0.75, seed: int = 42) -> list[float]:
    rng = random.Random(seed)
    n = max(1, int(duration * SAMPLE_RATE))
    phase = 0.0
    held = 0.0
    out: list[float] = []
    for i in range(n):
        t = i / n
        # Retro sample-and-hold noise that gets grainier as the explosion fades
        hold_step = max(2, int(3 + t * 22))
        if i % hold_step == 0:
            held = rng.uniform(-1.0, 1.0)
        freq = 120.0 * (1.0 - 0.72 * t)
        phase += max(25.0, freq) / SAMPLE_RATE
        rumble = _osc_triangle(phase)
        env = _env_ad(i, n, attack_ratio=0.01, decay_power=1.9)
        out.append((0.72 * held + 0.28 * rumble) * env * volume)
    return out


def synth_hit(duration: float = 0.16, volume: float = 0.65, seed: int = 99) -> list[float]:
    rng = random.Random(seed)
    n = max(1, int(duration * SAMPLE_RATE))
    phase = 0.0
    held = 0.0
    out: list[float] = []
    for i in range(n):
        t = i / n
        if i % 6 == 0:
            held = rng.uniform(-1.0, 1.0)
        freq = 270.0 - 185.0 * t
        phase += max(40.0, freq) / SAMPLE_RATE
        tone = _osc_square(phase, 0.5)
        env = _env_ad(i, n, attack_ratio=0.01, decay_power=1.8)
        out.append((0.55 * tone + 0.45 * held) * env * volume)
    return out


def generate_shmup_sfx() -> None:
    out = ROOT / "shmup_demo" / "assets" / "sfx"
    # Crisp retro laser pew
    write_wav(out / "laser.wav", synth_sweep(0.11, 1320.0, 260.0, "square", volume=0.45, duty=0.25, decay_power=1.8))
    # Lower alien plasma bolt
    write_wav(out / "enemy_shot.wav", synth_sweep(0.10, 620.0, 210.0, "triangle", volume=0.40, decay_power=1.5))
    # Crunchy 8-bit explosion
    write_wav(out / "explosion.wav", synth_explosion(0.34, volume=0.72, seed=101))
    # Bright ascending powerup arpeggio (C5-E5-G5-C6)
    write_wav(
        out / "powerup.wav",
        synth_arpeggio(
            [(523.25, 0.06), (659.25, 0.06), (783.99, 0.06), (1046.50, 0.12)],
            wave_type="square",
            volume=0.48,
            duty=0.25,
            harmonic=True,
        ),
    )
    # Player damage / impact hit
    write_wav(out / "hit.wav", synth_hit(0.18, volume=0.65, seed=202))


def generate_platformer_sfx() -> None:
    out = ROOT / "platformer_demo" / "assets" / "sfx"
    # Classic rising jump boing
    write_wav(out / "jump.wav", synth_sweep(0.16, 230.0, 680.0, "square", volume=0.45, duty=0.5, decay_power=1.2))
    # Classic 2-tone coin chime (B5 -> E6)
    write_wav(
        out / "coin.wav",
        synth_arpeggio(
            [(987.77, 0.065), (1318.51, 0.165)],
            wave_type="square",
            volume=0.46,
            duty=0.25,
            harmonic=True,
        ),
    )
    # Bouncy enemy stomp pop
    stomp_a = synth_sweep(0.06, 170.0, 420.0, "triangle", volume=0.60, decay_power=0.8)
    stomp_b = synth_sweep(0.08, 360.0, 110.0, "square", volume=0.45, duty=0.5, decay_power=1.9)
    write_wav(out / "stomp.wav", stomp_a + stomp_b)
    # Descending hurt buzz
    write_wav(
        out / "hurt.wav",
        synth_sweep(0.24, 340.0, 95.0, "saw", volume=0.55, decay_power=1.4, vibrato_hz=28.0, vibrato_depth=18.0),
    )
    # Joyful victory fanfare
    write_wav(
        out / "win.wav",
        synth_arpeggio(
            [
                (523.25, 0.09),  # C5
                (659.25, 0.09),  # E5
                (783.99, 0.09),  # G5
                (1046.50, 0.12), # C6
                (783.99, 0.08),  # G5
                (1046.50, 0.24), # C6 held
            ],
            wave_type="square",
            volume=0.50,
            duty=0.25,
            harmonic=True,
        ),
    )


# ============================================================================
# GLTF 2.0 BINARY (.GLB) PROCEDURAL 3D ASSET BUILDER (STDLIB ONLY)
# ============================================================================


class GlbBuilder:
    """Minimal spec-compliant glTF 2.0 binary (.glb) builder using Python stdlib only.

    Produces a single world-space multi-primitive mesh (grouped by material) so Raylib's
    `LoadModel` renders all level parts in exact world coordinates, plus named empty
    marker nodes (`spawn_*`, `collider_*`, `spawn_light_*`) with exact `translation`,
    `scale`, and `extras`.
    """

    def __init__(self, scene_name: str = "Scene") -> None:
        self.scene_name = scene_name
        self.materials: list[dict[str, object]] = []
        self._prim_verts: dict[int, list[tuple[float, float, float]]] = {}
        self._prim_norms: dict[int, list[tuple[float, float, float]]] = {}
        self._prim_uvs: dict[int, list[tuple[float, float]]] = {}
        self._prim_indices: dict[int, list[int]] = {}
        self.markers: list[dict[str, object]] = []

    def add_material(
        self,
        name: str,
        rgba: tuple[float, float, float, float],
        *,
        metallic: float = 0.05,
        roughness: float = 0.78,
        emissive: tuple[float, float, float] | None = None,
    ) -> int:
        mat: dict[str, object] = {
            "name": name,
            "pbrMetallicRoughness": {
                "baseColorFactor": [round(c, 4) for c in rgba],
                "metallicFactor": round(metallic, 4),
                "roughnessFactor": round(roughness, 4),
            },
        }
        if emissive is not None:
            mat["emissiveFactor"] = [round(c, 4) for c in emissive]
        idx = len(self.materials)
        self.materials.append(mat)
        self._prim_verts[idx] = []
        self._prim_norms[idx] = []
        self._prim_uvs[idx] = []
        self._prim_indices[idx] = []
        return idx

    def _add_quad(
        self,
        mat: int,
        p0: tuple[float, float, float],
        p1: tuple[float, float, float],
        p2: tuple[float, float, float],
        p3: tuple[float, float, float],
        normal: tuple[float, float, float],
        uv_scale: tuple[float, float] = (1.0, 1.0),
    ) -> None:
        base = len(self._prim_verts[mat])
        self._prim_verts[mat].extend([p0, p1, p2, p3])
        self._prim_norms[mat].extend([normal, normal, normal, normal])
        u, v = uv_scale
        self._prim_uvs[mat].extend([(0.0, 0.0), (u, 0.0), (u, v), (0.0, v)])
        self._prim_indices[mat].extend([base, base + 1, base + 2, base, base + 2, base + 3])

    def _add_tri(
        self,
        mat: int,
        p0: tuple[float, float, float],
        p1: tuple[float, float, float],
        p2: tuple[float, float, float],
    ) -> None:
        ux, uy, uz = p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]
        vx, vy, vz = p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]
        nx = uy * vz - uz * vy
        ny = uz * vx - ux * vz
        nz = ux * vy - uy * vx
        length = math.sqrt(nx * nx + ny * ny + nz * nz) or 1.0
        n = (nx / length, ny / length, nz / length)
        base = len(self._prim_verts[mat])
        self._prim_verts[mat].extend([p0, p1, p2])
        self._prim_norms[mat].extend([n, n, n])
        self._prim_uvs[mat].extend([(0.0, 0.0), (1.0, 0.0), (0.5, 1.0)])
        self._prim_indices[mat].extend([base, base + 1, base + 2])

    def add_box(
        self,
        cx: float,
        cy: float,
        cz: float,
        sx: float,
        sy: float,
        sz: float,
        mat: int,
    ) -> None:
        """Add an axis-aligned box centered at (cx, cy, cz) with full size (sx, sy, sz)."""
        hx, hy, hz = sx * 0.5, sy * 0.5, sz * 0.5
        x0, x1 = cx - hx, cx + hx
        y0, y1 = cy - hy, cy + hy
        z0, z1 = cz - hz, cz + hz

        # Front (+Z)
        self._add_quad(mat, (x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1), (0.0, 0.0, 1.0))
        # Back (-Z)
        self._add_quad(mat, (x1, y0, z0), (x0, y0, z0), (x0, y1, z0), (x1, y1, z0), (0.0, 0.0, -1.0))
        # Right (+X)
        self._add_quad(mat, (x1, y0, z1), (x1, y0, z0), (x1, y1, z0), (x1, y1, z1), (1.0, 0.0, 0.0))
        # Left (-X)
        self._add_quad(mat, (x0, y0, z0), (x0, y0, z1), (x0, y1, z1), (x0, y1, z0), (-1.0, 0.0, 0.0))
        # Top (+Y)
        self._add_quad(mat, (x0, y1, z1), (x1, y1, z1), (x1, y1, z0), (x0, y1, z0), (0.0, 1.0, 0.0))
        # Bottom (-Y)
        self._add_quad(mat, (x0, y0, z0), (x1, y0, z0), (x1, y0, z1), (x0, y0, z1), (0.0, -1.0, 0.0))

    def add_octahedron(
        self,
        cx: float,
        cy: float,
        cz: float,
        rx: float,
        ry: float,
        rz: float,
        mat: int,
    ) -> None:
        """Add a faceted crystal / diamond octahedron centered at (cx, cy, cz)."""
        top = (cx, cy + ry, cz)
        bot = (cx, cy - ry, cz)
        ring = [
            (cx + rx, cy, cz),
            (cx, cy, cz - rz),
            (cx - rx, cy, cz),
            (cx, cy, cz + rz),
        ]
        for i in range(4):
            a = ring[i]
            b = ring[(i + 1) % 4]
            self._add_tri(mat, a, b, top)
            self._add_tri(mat, b, a, bot)

    def add_cylinder(
        self,
        cx: float,
        cy: float,
        cz: float,
        radius: float,
        height: float,
        mat: int,
        segments: int = 10,
    ) -> None:
        """Add a vertical cylinder centered at (cx, cy, cz)."""
        y0 = cy - height * 0.5
        y1 = cy + height * 0.5
        top_c = (cx, y1, cz)
        bot_c = (cx, y0, cz)
        for i in range(segments):
            a0 = (math.tau * i) / segments
            a1 = (math.tau * (i + 1)) / segments
            c0, s0 = math.cos(a0), math.sin(a0)
            c1, s1 = math.cos(a1), math.sin(a1)
            p00 = (cx + c0 * radius, y0, cz + s0 * radius)
            p10 = (cx + c1 * radius, y0, cz + s1 * radius)
            p11 = (cx + c1 * radius, y1, cz + s1 * radius)
            p01 = (cx + c0 * radius, y1, cz + s0 * radius)
            am = 0.5 * (a0 + a1)
            # Note: CCW from outside (+X -> -Z is +Y cross, so swap order to match +Y up)
            self._add_quad(mat, p10, p00, p01, p11, (math.cos(am), 0.0, math.sin(am)))
            self._add_tri(mat, top_c, p11, p01)
            self._add_tri(mat, bot_c, p00, p10)

    def add_marker(
        self,
        name: str,
        translation: tuple[float, float, float],
        *,
        scale: tuple[float, float, float] | None = None,
        extras: dict[str, object] | None = None,
    ) -> None:
        node: dict[str, object] = {
            "name": name,
            "translation": [round(float(v), 4) for v in translation],
        }
        if scale is not None:
            node["scale"] = [round(float(v), 4) for v in scale]
        if extras is not None:
            node["extras"] = extras
        self.markers.append(node)

    def add_collider_box(
        self,
        name: str,
        cx: float,
        cy: float,
        cz: float,
        sx: float,
        sy: float,
        sz: float,
    ) -> None:
        self.add_marker(
            name,
            (cx, cy, cz),
            scale=(sx, sy, sz),
            extras={"kind": "box", "size": [round(sx, 4), round(sy, 4), round(sz, 4)]},
        )

    def write_glb(self, path: Path) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        bin_buf = bytearray()
        buffer_views: list[dict[str, object]] = []
        accessors: list[dict[str, object]] = []
        primitives: list[dict[str, object]] = []

        def align4() -> None:
            rem = len(bin_buf) % 4
            if rem:
                bin_buf.extend(b"\x00" * (4 - rem))

        def push_view(data: bytes, target: int) -> int:
            align4()
            offset = len(bin_buf)
            bin_buf.extend(data)
            bv_idx = len(buffer_views)
            buffer_views.append(
                {
                    "buffer": 0,
                    "byteOffset": offset,
                    "byteLength": len(data),
                    "target": target,
                }
            )
            return bv_idx

        for mat_idx in range(len(self.materials)):
            verts = self._prim_verts[mat_idx]
            if not verts:
                continue
            norms = self._prim_norms[mat_idx]
            uvs = self._prim_uvs[mat_idx]
            indices = self._prim_indices[mat_idx]

            # Positions (VEC3 float)
            pos_bytes = bytearray()
            min_p = [verts[0][0], verts[0][1], verts[0][2]]
            max_p = [verts[0][0], verts[0][1], verts[0][2]]
            for x, y, z in verts:
                pos_bytes.extend(struct.pack("<fff", x, y, z))
                if x < min_p[0]:
                    min_p[0] = x
                if y < min_p[1]:
                    min_p[1] = y
                if z < min_p[2]:
                    min_p[2] = z
                if x > max_p[0]:
                    max_p[0] = x
                if y > max_p[1]:
                    max_p[1] = y
                if z > max_p[2]:
                    max_p[2] = z
            pos_bv = push_view(bytes(pos_bytes), 34962)
            pos_acc = len(accessors)
            accessors.append(
                {
                    "bufferView": pos_bv,
                    "componentType": 5126,
                    "count": len(verts),
                    "type": "VEC3",
                    "min": [round(v, 5) for v in min_p],
                    "max": [round(v, 5) for v in max_p],
                }
            )

            # Normals (VEC3 float)
            norm_bytes = bytearray()
            for nx, ny, nz in norms:
                norm_bytes.extend(struct.pack("<fff", nx, ny, nz))
            norm_bv = push_view(bytes(norm_bytes), 34962)
            norm_acc = len(accessors)
            accessors.append(
                {
                    "bufferView": norm_bv,
                    "componentType": 5126,
                    "count": len(norms),
                    "type": "VEC3",
                }
            )

            # Texcoords (VEC2 float)
            uv_bytes = bytearray()
            for u, v in uvs:
                uv_bytes.extend(struct.pack("<ff", u, v))
            uv_bv = push_view(bytes(uv_bytes), 34962)
            uv_acc = len(accessors)
            accessors.append(
                {
                    "bufferView": uv_bv,
                    "componentType": 5126,
                    "count": len(uvs),
                    "type": "VEC2",
                }
            )

            # Indices (SCALAR unsigned short or unsigned int)
            use_u32 = len(verts) > 65535
            idx_bytes = bytearray()
            fmt = "<I" if use_u32 else "<H"
            for idx in indices:
                idx_bytes.extend(struct.pack(fmt, idx))
            idx_bv = push_view(bytes(idx_bytes), 34963)
            idx_acc = len(accessors)
            accessors.append(
                {
                    "bufferView": idx_bv,
                    "componentType": 5125 if use_u32 else 5123,
                    "count": len(indices),
                    "type": "SCALAR",
                }
            )

            primitives.append(
                {
                    "attributes": {
                        "POSITION": pos_acc,
                        "NORMAL": norm_acc,
                        "TEXCOORD_0": uv_acc,
                    },
                    "indices": idx_acc,
                    "material": mat_idx,
                }
            )

        align4()
        nodes: list[dict[str, object]] = [{"name": "level_geometry", "mesh": 0}]
        nodes.extend(self.markers)

        gltf: dict[str, object] = {
            "asset": {"version": "2.0", "generator": "divyr-generate-assets"},
            "scene": 0,
            "scenes": [{"name": self.scene_name, "nodes": list(range(len(nodes)))}],
            "nodes": nodes,
            "meshes": [{"name": f"{self.scene_name}Mesh", "primitives": primitives}],
            "materials": self.materials,
            "buffers": [{"byteLength": len(bin_buf)}],
            "bufferViews": buffer_views,
            "accessors": accessors,
        }

        json_bytes = json.dumps(gltf, separators=(",", ":")).encode("utf-8")
        json_pad = (4 - (len(json_bytes) % 4)) % 4
        json_chunk = json_bytes + (b" " * json_pad)

        bin_chunk = bytes(bin_buf)
        total_length = 12 + 8 + len(json_chunk) + 8 + len(bin_chunk)
        header = struct.pack("<4sII", b"glTF", 2, total_length)
        chunk0 = struct.pack("<II", len(json_chunk), 0x4E4F534A) + json_chunk
        chunk1 = struct.pack("<II", len(bin_chunk), 0x004E4942) + bin_chunk
        path.write_bytes(header + chunk0 + chunk1)


def generate_platformer_25d_assets() -> None:
    """Generate 2.5D platformer .glb level, 2D .dfpg billboard sprites, and retro SFX."""
    base = ROOT / "platformer_25d_demo" / "assets"

    # 1. Reuse crisp pixel-art platformer sprites inside platformer_25d_demo/assets/sprites.dfpg
    src_fpg = ROOT / "platformer_demo" / "assets" / "platformer.dfpg"
    dst_fpg = base / "sprites.dfpg"
    dst_fpg.mkdir(parents=True, exist_ok=True)
    sprite_files = (
        "hero_idle.png",
        "hero_run1.png",
        "hero_run2.png",
        "hero_jump.png",
        "coin_1.png",
        "coin_2.png",
        "slime_1.png",
        "slime_2.png",
        "flag_1.png",
        "flag_2.png",
        "sparkle.png",
    )
    for fname in sprite_files:
        src = src_fpg / fname
        if src.exists():
            (dst_fpg / fname).write_bytes(src.read_bytes())

    atlas = {
        "version": "1.0",
        "name": "skybridge_25d_sprites",
        "graphs": [
            {
                "id": 1,
                "alias": "hero_idle",
                "image": "hero_idle.png",
                "control_points": [{"id": 0, "x": 8, "y": 15}, {"id": 1, "x": 8, "y": 15}],
            },
            {
                "id": 2,
                "alias": "hero_run1",
                "image": "hero_run1.png",
                "control_points": [{"id": 0, "x": 8, "y": 15}, {"id": 1, "x": 8, "y": 15}],
            },
            {
                "id": 3,
                "alias": "hero_run2",
                "image": "hero_run2.png",
                "control_points": [{"id": 0, "x": 8, "y": 15}, {"id": 1, "x": 8, "y": 15}],
            },
            {
                "id": 4,
                "alias": "hero_jump",
                "image": "hero_jump.png",
                "control_points": [{"id": 0, "x": 8, "y": 15}, {"id": 1, "x": 8, "y": 15}],
            },
            {
                "id": 20,
                "alias": "coin_1",
                "image": "coin_1.png",
                "control_points": [{"id": 0, "x": 6, "y": 6}],
            },
            {
                "id": 21,
                "alias": "coin_2",
                "image": "coin_2.png",
                "control_points": [{"id": 0, "x": 6, "y": 6}],
            },
            {
                "id": 30,
                "alias": "slime_1",
                "image": "slime_1.png",
                "control_points": [{"id": 0, "x": 7, "y": 11}],
            },
            {
                "id": 31,
                "alias": "slime_2",
                "image": "slime_2.png",
                "control_points": [{"id": 0, "x": 7, "y": 11}],
            },
            {
                "id": 40,
                "alias": "flag_1",
                "image": "flag_1.png",
                "control_points": [{"id": 0, "x": 8, "y": 23}],
            },
            {
                "id": 41,
                "alias": "flag_2",
                "image": "flag_2.png",
                "control_points": [{"id": 0, "x": 8, "y": 23}],
            },
            {
                "id": 50,
                "alias": "sparkle",
                "image": "sparkle.png",
                "control_points": [{"id": 0, "x": 4, "y": 4}],
            },
        ],
    }
    (dst_fpg / "atlas.json").write_text(json.dumps(atlas, indent=2) + "\n", encoding="utf-8")

    # 2. Retro SFX
    sfx_out = base / "sfx"
    write_wav(sfx_out / "jump.wav", synth_sweep(0.15, 250.0, 700.0, "square", volume=0.42, duty=0.5, decay_power=1.2))
    write_wav(
        sfx_out / "coin.wav",
        synth_arpeggio([(987.77, 0.06), (1318.51, 0.15)], wave_type="square", volume=0.45, duty=0.25, harmonic=True),
    )
    write_wav(
        sfx_out / "stomp.wav",
        synth_sweep(0.06, 180.0, 440.0, "triangle", volume=0.55, decay_power=0.8)
        + synth_sweep(0.08, 350.0, 120.0, "square", volume=0.42, decay_power=1.8),
    )
    write_wav(
        sfx_out / "hurt.wav",
        synth_sweep(0.22, 330.0, 95.0, "saw", volume=0.50, decay_power=1.4, vibrato_hz=26.0, vibrato_depth=16.0),
    )
    write_wav(
        sfx_out / "win.wav",
        synth_arpeggio(
            [(523.25, 0.08), (659.25, 0.08), (783.99, 0.08), (1046.50, 0.22)],
            wave_type="square",
            volume=0.48,
            duty=0.25,
            harmonic=True,
        ),
    )

    # 3. 3D Skybridge Level (.glb) with embedded colliders & spawn markers
    glb = GlbBuilder("Skybridge25D")
    mat_grass = glb.add_material("GrassTop", (0.24, 0.74, 0.36, 1.0), roughness=0.82)
    mat_stone = glb.add_material("BridgeStone", (0.36, 0.39, 0.47, 1.0), roughness=0.88)
    mat_brick = glb.add_material("TerracottaBrick", (0.76, 0.44, 0.26, 1.0), roughness=0.75)
    mat_pillar = glb.add_material("BgPillar", (0.24, 0.28, 0.40, 1.0), roughness=0.90)
    mat_gold = glb.add_material("GoalTrim", (0.95, 0.78, 0.24, 1.0), metallic=0.4, roughness=0.35)

    def add_platform(name: str, x0: float, x1: float, top_y: float, thickness: float, depth: float, brick: bool = False) -> None:
        cx = (x0 + x1) * 0.5
        sx = x1 - x0
        cy = top_y - thickness * 0.5
        if brick:
            glb.add_box(cx, cy, 0.0, sx, thickness, depth, mat_brick)
        else:
            cap_h = min(0.28, thickness * 0.35)
            body_h = max(0.2, thickness - cap_h)
            glb.add_box(cx, top_y - cap_h * 0.5, 0.0, sx, cap_h, depth + 0.1, mat_grass)
            glb.add_box(cx, top_y - cap_h - body_h * 0.5, 0.0, sx, body_h, depth, mat_stone)
        glb.add_collider_box(name, cx, cy, 0.0, sx, thickness, depth)

    # Main walkable skybridge segments (all aligned along z=0)
    add_platform("collider_ground_0", -4.0, 6.0, 0.0, 1.6, 3.0)
    add_platform("collider_plat_1", 7.4, 11.4, 1.2, 0.8, 2.6, brick=True)
    add_platform("collider_plat_2", 12.6, 18.6, 0.0, 1.6, 3.0)
    add_platform("collider_plat_3", 14.5, 17.5, 2.4, 0.7, 2.2, brick=True)
    add_platform("collider_plat_4", 20.0, 24.4, 1.4, 0.8, 2.6, brick=True)
    add_platform("collider_plat_5", 25.6, 33.6, 0.0, 1.6, 3.0)

    # Goal pedestal at far right
    glb.add_box(31.5, 0.35, 0.0, 2.2, 0.7, 2.2, mat_gold)
    glb.add_collider_box("collider_goal_pedestal", 31.5, 0.35, 0.0, 2.2, 0.7, 2.2)

    # Scenic background pillars & arches (behind z=-3.2 for true 3D perspective parallax)
    for px in (-2.0, 5.0, 12.0, 19.0, 26.0, 33.0):
        glb.add_box(px, 1.8, -3.6, 1.2, 7.2, 1.2, mat_pillar)
        glb.add_box(px, 5.5, -3.6, 1.6, 0.45, 1.6, mat_stone)
    # Connecting sky arch lintels
    for ax in (1.5, 15.5, 29.5):
        glb.add_box(ax, 5.2, -3.6, 6.4, 0.65, 1.0, mat_pillar)

    # Named empty markers for automatic process spawning
    glb.add_marker("spawn_player", (0.0, 0.85, 0.0))

    coin_coords = [
        (3.0, 1.1, 0.0),
        (8.6, 2.2, 0.0),
        (10.2, 2.2, 0.0),
        (15.2, 3.4, 0.0),
        (16.8, 3.4, 0.0),
        (21.4, 2.4, 0.0),
        (23.0, 2.4, 0.0),
        (28.0, 1.1, 0.0),
    ]
    for i, pos in enumerate(coin_coords):
        glb.add_marker(f"spawn_coin_{i}", pos)

    enemy_coords = [
        (15.6, 0.6, 0.0),
        (22.2, 2.0, 0.0),
        (28.8, 0.6, 0.0),
    ]
    for i, pos in enumerate(enemy_coords):
        glb.add_marker(f"spawn_enemy_{i}", pos)

    glb.add_marker("spawn_goal", (31.5, 1.45, 0.0))

    glb.write_glb(base / "models" / "level1.glb")


def generate_dungeon_3d_assets() -> None:
    """Generate 3D obsidian crypt arena .glb, actor .glb models, and retro SFX."""
    base = ROOT / "dungeon_3d_demo" / "assets"

    # 1. Retro SFX
    sfx_out = base / "sfx"
    write_wav(
        sfx_out / "pickup.wav",
        synth_arpeggio(
            [(659.25, 0.055), (880.0, 0.055), (1318.51, 0.14)],
            wave_type="triangle",
            volume=0.52,
            harmonic=True,
        ),
    )
    write_wav(sfx_out / "dash.wav", synth_sweep(0.14, 520.0, 180.0, "saw", volume=0.40, decay_power=1.6))
    write_wav(sfx_out / "hurt.wav", synth_hit(0.20, volume=0.60, seed=303))
    write_wav(
        sfx_out / "win.wav",
        synth_arpeggio(
            [(523.25, 0.08), (659.25, 0.08), (783.99, 0.08), (1046.5, 0.12), (1318.51, 0.24)],
            wave_type="square",
            volume=0.46,
            duty=0.25,
            harmonic=True,
        ),
    )

    # 2. Dungeon Arena (.glb) with walls, pillars, rune dais, colliders & spawn markers
    arena = GlbBuilder("ObsidianCrypt3D")
    mat_floor = arena.add_material("CryptFloor", (0.16, 0.18, 0.26, 1.0), roughness=0.88)
    mat_dais = arena.add_material("IndigoDais", (0.28, 0.30, 0.62, 1.0), metallic=0.2, roughness=0.55)
    mat_wall = arena.add_material("ObsidianWall", (0.11, 0.13, 0.20, 1.0), roughness=0.85)
    mat_pillar = arena.add_material("CarvedPillar", (0.24, 0.27, 0.38, 1.0), roughness=0.78)
    mat_brazier = arena.add_material(
        "AmberFlame",
        (1.0, 0.62, 0.18, 1.0),
        roughness=0.35,
        emissive=(0.9, 0.45, 0.08),
    )

    # Floor slab (top surface at y = 0.0)
    arena.add_box(0.0, -0.5, 0.0, 24.0, 1.0, 24.0, mat_floor)
    arena.add_collider_box("collider_floor", 0.0, -0.5, 0.0, 24.0, 1.0, 24.0)

    # Central decorative rune dais (low step)
    arena.add_box(0.0, 0.08, 0.0, 5.2, 0.16, 5.2, mat_dais)

    # Perimeter walls (24x24 arena, wall height 3.4)
    walls = [
        ("collider_wall_n", 0.0, 1.7, -12.0, 24.8, 3.4, 1.0),
        ("collider_wall_s", 0.0, 1.7, 12.0, 24.8, 3.4, 1.0),
        ("collider_wall_w", -12.0, 1.7, 0.0, 1.0, 3.4, 24.8),
        ("collider_wall_e", 12.0, 1.7, 0.0, 1.0, 3.4, 24.8),
    ]
    for wname, cx, cy, cz, sx, sy, sz in walls:
        arena.add_box(cx, cy, cz, sx, sy, sz, mat_wall)
        arena.add_collider_box(wname, cx, cy, cz, sx, sy, sz)

    # 4 corner-quadrant pillars with glowing amber braziers
    pillar_positions = [(-5.5, -5.5), (5.5, -5.5), (-5.5, 5.5), (5.5, 5.5)]
    for i, (px, pz) in enumerate(pillar_positions):
        arena.add_box(px, 1.8, pz, 1.6, 3.6, 1.6, mat_pillar)
        arena.add_box(px, 0.25, pz, 2.0, 0.5, 2.0, mat_wall)
        arena.add_octahedron(px, 4.05, pz, 0.45, 0.55, 0.45, mat_brazier)
        arena.add_collider_box(f"collider_pillar_{i}", px, 1.8, pz, 1.8, 3.6, 1.8)
        arena.add_marker(f"spawn_light_{i}", (px, 4.2, pz))

    # Named spawn markers
    arena.add_marker("spawn_player", (0.0, 0.85, 8.2))

    relic_positions = [
        (0.0, 0.9, 0.0),
        (-8.8, 0.9, -8.8),
        (8.8, 0.9, -8.8),
        (-8.8, 0.9, 8.8),
        (8.8, 0.9, 8.8),
        (0.0, 0.9, -9.2),
    ]
    for i, pos in enumerate(relic_positions):
        arena.add_marker(f"spawn_coin_{i}", pos, extras={"kind": "relic"})

    sentinel_positions = [
        (-7.5, 0.95, 0.0),
        (7.5, 0.95, 0.0),
        (0.0, 0.95, -6.5),
    ]
    for i, pos in enumerate(sentinel_positions):
        arena.add_marker(f"spawn_enemy_{i}", pos, extras={"patrol_radius": 3.2})

    arena.write_glb(base / "models" / "dungeon.glb")

    # 3. Standalone actor models (.glb)
    hero = GlbBuilder("HeroKnight")
    h_cloak = hero.add_material("HeroIndigo", (0.38, 0.42, 0.95, 1.0), metallic=0.15, roughness=0.55)
    h_armor = hero.add_material("HeroSteel", (0.78, 0.84, 0.92, 1.0), metallic=0.5, roughness=0.35)
    h_visor = hero.add_material("HeroVisor", (0.30, 0.92, 1.0, 1.0), emissive=(0.15, 0.55, 0.70))
    hero.add_cylinder(0.0, 0.0, 0.0, 0.38, 0.95, h_cloak, segments=10)
    hero.add_box(0.0, 0.20, 0.0, 0.88, 0.28, 0.42, h_armor)
    hero.add_box(0.0, 0.68, 0.0, 0.44, 0.44, 0.44, h_armor)
    hero.add_box(0.0, 0.70, -0.23, 0.34, 0.14, 0.08, h_visor)
    hero.write_glb(base / "models" / "hero_knight.glb")

    sentinel = GlbBuilder("EnemySentinel")
    s_core = sentinel.add_material("CrimsonCrystal", (0.92, 0.22, 0.34, 1.0), metallic=0.25, roughness=0.30, emissive=(0.35, 0.05, 0.10))
    s_ring = sentinel.add_material("DarkIron", (0.20, 0.18, 0.28, 1.0), metallic=0.6, roughness=0.45)
    sentinel.add_octahedron(0.0, 0.0, 0.0, 0.52, 0.82, 0.52, s_core)
    sentinel.add_box(0.0, 0.0, 0.0, 1.05, 0.16, 0.22, s_ring)
    sentinel.add_box(0.0, 0.0, 0.0, 0.22, 0.16, 1.05, s_ring)
    sentinel.write_glb(base / "models" / "enemy_sentinel.glb")

    relic = GlbBuilder("RelicGem")
    r_gold = relic.add_material("RelicGold", (1.0, 0.84, 0.22, 1.0), metallic=0.55, roughness=0.22, emissive=(0.45, 0.32, 0.04))
    relic.add_octahedron(0.0, 0.0, 0.0, 0.36, 0.56, 0.36, r_gold)
    relic.write_glb(base / "models" / "relic_gem.glb")


# ============================================================================
# LUMEN CRYPT DEMO (2D Dynamic Lighting Dungeon) SPRITES & SFX
# ============================================================================

CRYPT_PALETTE: dict[str, tuple[int, int, int, int]] = {
    ".": (0, 0, 0, 0),
    "K": (20, 22, 34, 255),     # deep slate outline
    "D": (54, 60, 82, 255),     # dark stone mortar
    "S": (96, 106, 134, 255),   # mid stone
    "L": (142, 154, 184, 255),  # light stone highlight
    "B": (72, 78, 104, 255),    # floor stone base
    "b": (58, 64, 88, 255),     # floor stone seam
    "M": (64, 124, 94, 255),    # crypt moss
    "m": (42, 86, 68, 255),     # dark moss
    "W": (248, 250, 255, 255),  # pure white core
    "P": (255, 212, 174, 255),  # skin peach
    "C": (82, 118, 214, 255),   # explorer indigo cloak
    "c": (48, 72, 152, 255),    # dark cloak shadow
    "H": (132, 76, 44, 255),    # leather hood/boots
    "Y": (255, 234, 96, 255),   # bright flame yellow
    "O": (255, 148, 42, 255),   # warm torch orange
    "R": (228, 66, 62, 255),    # deep ember red
    "A": (92, 238, 255, 255),   # astral cyan
    "a": (38, 152, 212, 255),   # deep cyan
    "E": (92, 245, 162, 255),   # emerald glow
    "e": (34, 160, 102, 255),   # deep emerald
    "V": (204, 98, 255, 255),   # spectral violet
    "v": (118, 42, 178, 255),   # dark violet
    "I": (122, 132, 152, 255),  # iron brazier bowl
    "i": (74, 82, 98, 255),     # dark iron
}


def generate_lumen_crypt_assets() -> None:
    base = ROOT / "lumen_crypt_demo" / "assets"
    out = base / "sprites.dfpg"
    sfx_out = base / "sfx"

    # 1. Stone floor tile (16x16)
    floor_stone = [
        "bBBBBBBBbBBBBBBb",
        "BBBBBBBBBBBBBBBB",
        "BBBSBBBBBBBBBBBB",
        "BBBBBBBBBBBSBBBB",
        "BBBBBBBBBBBBBBBB",
        "BBBBBBBBBBBBBBBB",
        "bBBBBBBBbBBBBBBb",
        "bbbbbbbbbbbbbbbb",
        "BBBBbBBBBBBBbBBB",
        "BBBBBBBBBBBBBBBB",
        "BBBBBBBBBBBBBSBB",
        "BBSBBBBBBBBBBBBB",
        "BBBBBBBBBBBBBBBB",
        "BBBBBBBBBBBBBBBB",
        "BBBBbBBBBBBBbBBB",
        "bbbbbbbbbbbbbbbb",
    ]
    save_sprite(out / "floor_stone.png", floor_stone, CRYPT_PALETTE)

    # 2. Mossy stone floor tile (16x16)
    floor_moss = [
        "bBBBBBBBbBMMBBBb",
        "BBBBBBBBBMmMBBBB",
        "BBBSBBBBBBBBBBBB",
        "BBBBBBBBBBBSBBBB",
        "BMMBBBBBBBBBBBBB",
        "BMmMBBBBBBBBBBBB",
        "bBBBBBBBbBBBBBBb",
        "bbbbbbbbbbbbbbbb",
        "BBBBbBBBBBBBbBBB",
        "BBBBBBBBBBMMBBBB",
        "BBBBBBBBBMmMBBBB",
        "BBSBBBBBBBBBBBBB",
        "BBBBBBBBBBBBBBBB",
        "BBBBBBBBBBBBMMBB",
        "BBBBbBBBBBBbmMBB",
        "bbbbbbbbbbbbbbbb",
    ]
    save_sprite(out / "floor_moss.png", floor_moss, CRYPT_PALETTE)

    # 3. Carved crypt wall tile (16x16)
    wall_brick = [
        "LLLLLLLLLLLLLLLL",
        "LSSSSSSDLSSSSSSD",
        "LSSSSSSDLSSSSSSD",
        "LSSSSSSDLSSSSSSD",
        "DDDDDDDDDDDDDDDD",
        "SSSDLSSSSSSSDLSS",
        "SSSDLSSSSSSSDLSS",
        "SSSDLSSSSSSSDLSS",
        "DDDDDDDDDDDDDDDD",
        "LSSSSSSDLSSSSSSD",
        "LSSSSSSDLSSSSSSD",
        "LSSSSSSDLSSSSSSD",
        "DDDDDDDDDDDDDDDD",
        "KDDDDDDDDDDDDDDK",
        "KKKKKKKKKKKKKKKK",
        "KKKKKKKKKKKKKKKK",
    ]
    save_sprite(out / "wall_brick.png", wall_brick, CRYPT_PALETTE)

    # 4. Carved pillar tile (16x16)
    wall_pillar = [
        "KLLLLLLLLLLLLLLK",
        "KLSSSSSSSSSSSSLK",
        "KLSLLLLLLLLLLSLK",
        "KLSLDDDDDDDDLSLK",
        "KLSLDSSSSSSDLSLK",
        "KLSLDSLLLLSDLSLK",
        "KLSLDSLSSLSDLSLK",
        "KLSLDSLSSLSDLSLK",
        "KLSLDSLLLLSDLSLK",
        "KLSLDSSSSSSDLSLK",
        "KLSLDDDDDDDDLSLK",
        "KLSLLLLLLLLLLSLK",
        "KLSSSSSSSSSSSSLK",
        "KDDDDDDDDDDDDDDK",
        "KKKKKKKKKKKKKKKK",
        "KKKKKKKKKKKKKKKK",
    ]
    save_sprite(out / "wall_pillar.png", wall_pillar, CRYPT_PALETTE)

    # 10. Explorer frame 1 (16x16, holding glowing lantern on right)
    hero_1 = [
        "....KKKKKK......",
        "...KHHHHHHK.....",
        "..KHHCCCCHHK....",
        "..KHPPPPPPKK....",
        "..KPPKPPKPPK....",
        "..KPPPPPPPPK....",
        "...KCCCCCCK.KYK.",
        "..KCCCCCCCCKYWYK",
        "..KCCcCCcCCKOYOK",
        "..KCCCCCCCCK.KK.",
        "...KCCCCCCK.....",
        "...KccKKccK.....",
        "...Kcc..ccK.....",
        "...KHH..HHK.....",
        "...KHH..HHK.....",
        "...KKK..KKK.....",
    ]
    save_sprite(out / "hero_1.png", hero_1, CRYPT_PALETTE)

    # 11. Explorer frame 2 (walk stride, 16x16)
    hero_2 = [
        "................",
        "....KKKKKK......",
        "...KHHHHHHK.....",
        "..KHHCCCCHHK....",
        "..KHPPPPPPKK....",
        "..KPPKPPKPPK....",
        "..KPPPPPPPPKKYK.",
        "...KCCCCCCCCYWYK",
        "..KCCCCCCCCKOYOK",
        "..KCCcCCcCCK.KK.",
        "...KCCCCCCK.....",
        "....KccKKccK....",
        "...KHHK..KHHK...",
        "..KHHK....KHHK..",
        "..KKK......KKK..",
        "................",
    ]
    save_sprite(out / "hero_2.png", hero_2, CRYPT_PALETTE)

    # 20. Unlit brazier (16x16)
    brazier_off = [
        "................",
        "................",
        "................",
        "................",
        "................",
        "....KKKKKKKK....",
        "...KIIIIIIIIK...",
        "..KIiDDDDDDiIK..",
        "..KIIIIIIIIIIK..",
        "...KiiiiiiiiK...",
        "....KiiKKiiK....",
        ".....KiiiiK.....",
        "....KiiiiiiK....",
        "...KIIIIIIIIK...",
        "...KKKKKKKKKK...",
        "................",
    ]
    save_sprite(out / "brazier_off.png", brazier_off, CRYPT_PALETTE)

    # 21. Lit brazier frame 1 (16x16)
    brazier_on_1 = [
        ".......OO.......",
        "......OYYO......",
        ".....ROYYOR.....",
        "....ROYYWYOR....",
        "....ROWWWWOR....",
        "...KROYYYYORK...",
        "...KIIIIIIIIK...",
        "..KIiRRRRRRiIK..",
        "..KIIIIIIIIIIK..",
        "...KiiiiiiiiK...",
        "....KiiKKiiK....",
        ".....KiiiiK.....",
        "....KiiiiiiK....",
        "...KIIIIIIIIK...",
        "...KKKKKKKKKK...",
        "................",
    ]
    save_sprite(out / "brazier_on_1.png", brazier_on_1, CRYPT_PALETTE)

    # 22. Lit brazier frame 2 (16x16)
    brazier_on_2 = [
        "........OO......",
        ".......OYYO.....",
        "......ROYYOR....",
        ".....ROYWYYOR...",
        "....ROWWWWYYR...",
        "...KROYYYYORK...",
        "...KIIIIIIIIK...",
        "..KIiOOOOOOiIK..",
        "..KIIIIIIIIIIK..",
        "...KiiiiiiiiK...",
        "....KiiKKiiK....",
        ".....KiiiiK.....",
        "....KiiiiiiK....",
        "...KIIIIIIIIK...",
        "...KKKKKKKKKK...",
        "................",
    ]
    save_sprite(out / "brazier_on_2.png", brazier_on_2, CRYPT_PALETTE)

    # 30-32. Glowing crystals (12x12)
    def make_crystal(hi: str, mid: str, dark: str) -> list[str]:
        return [
            ".....KK.....",
            "....K" + hi + hi + "K....",
            "...K" + hi + "WW" + mid + "K...",
            "..K" + hi + "W" + hi + hi + mid + mid + "K..",
            ".K" + hi + "W" + hi + hi + mid + mid + dark + dark + "K.",
            ".K" + hi + hi + mid + mid + mid + dark + dark + dark + "K.",
            ".K" + mid + mid + mid + dark + dark + dark + dark + dark + "K.",
            "..K" + mid + mid + dark + dark + dark + dark + "K..",
            "...K" + mid + dark + dark + dark + "K...",
            "....K" + dark + dark + "K....",
            ".....KK.....",
            "............",
        ]

    save_sprite(out / "crystal_cyan.png", make_crystal("A", "A", "a"), CRYPT_PALETTE)
    save_sprite(out / "crystal_emerald.png", make_crystal("E", "E", "e"), CRYPT_PALETTE)
    save_sprite(out / "crystal_gold.png", make_crystal("Y", "O", "R"), CRYPT_PALETTE)

    # 40-41. Shadow Wisp (14x14)
    wisp_1 = [
        "....KKKKKK....",
        "..KKvvvvvvKK..",
        ".KvvVVVVVVvvK.",
        ".KvVVVVVVVVvK.",
        "KvVVWWVVWWVVvK",
        "KvVVWYVVYWVVvK",
        "KvVVVVVVVVVVvK",
        "KvvVVvvvvVVvvK",
        ".KvvvVVVVvvvK.",
        ".Kv.KvvvvK.vK.",
        "..K..KvvK..K..",
        ".....KvvK.....",
        "......KK......",
        "..............",
    ]
    wisp_2 = [
        "..............",
        "....KKKKKK....",
        "..KKvvvvvvKK..",
        ".KvvVVVVVVvvK.",
        "KvVVVVVVVVVVvK",
        "KvVVWWVVWWVVvK",
        "KvVVWYVVYWVVvK",
        "KvVVVVVVVVVVvK",
        ".KvvVVvvVVvvK.",
        "..Kvv.KK.vvK..",
        "...K..vv..K...",
        ".....KvvK.....",
        "......KK......",
        "..............",
    ]
    save_sprite(out / "wisp_1.png", wisp_1, CRYPT_PALETTE)
    save_sprite(out / "wisp_2.png", wisp_2, CRYPT_PALETTE)

    # 50-51. Lumen Bolt orb (10x10)
    bolt_1 = [
        "...YYYY...",
        "..YWWWWY..",
        ".YWWAAWWY.",
        "YWAWWWWWAY",
        "YWAWWWWWAY",
        "YWAWWWWWAY",
        ".YWWAAWWY.",
        "..YWWWWY..",
        "...YYYY...",
        "..........",
    ]
    bolt_2 = [
        "...AAAA...",
        "..AYWWYA..",
        ".AYWWWWYA.",
        "AYWWWWWWYA",
        "AYWWWWWWYA",
        "AYWWWWWWYA",
        ".AYWWWWYA.",
        "..AYWWYA..",
        "...AAAA...",
        "..........",
    ]
    save_sprite(out / "bolt_1.png", bolt_1, CRYPT_PALETTE)
    save_sprite(out / "bolt_2.png", bolt_2, CRYPT_PALETTE)

    # 60-61. Exit Portal (20x20)
    portal_1 = [
        "......AAAAAAAA......",
        "....AAaaaaaaaaAA....",
        "...AaAAWWWWWWAAaA...",
        "..AaAWWYYYYYYWWAaA..",
        ".AaAWYYWWWWWWYYWAaA.",
        ".AaAWYWWAAAAWWYWAaA.",
        "AaAAYWWAWWWWAAWYAAaA",
        "AaAYWWAWWWWWWAAWYAAa",
        "AaAYWWAWWWWWWAAWYAAa",
        "AaAYWWAWWWWWWAAWYAAa",
        "AaAYWWAWWWWWWAAWYAAa",
        "AaAAYWWAWWWWAAWYAAaA",
        ".AaAWYWWAAAAWWYWAaA.",
        ".AaAWYYWWWWWWYYWAaA.",
        "..AaAWWYYYYYYWWAaA..",
        "...AaAAWWWWWWAAaA...",
        "....AAaaaaaaaaAA....",
        "......AAAAAAAA......",
        "....................",
        "....................",
    ]
    portal_2 = [
        "......YYYYYYYY......",
        "....YYAAAAAAAAYY....",
        "...YAAAWWWWWWAAAY...",
        "..YAAWWAAAAAAWWAAY..",
        ".YAAWAAWWWWWWAAWAAY.",
        ".YAAWAWWYYYYWWWAWAY.",
        "YAAAWAAWWWWWWAWAAWAY",
        "YAAWAAWWWWWWWWAAWAAY",
        "YAAWAAWWWWWWWWAAWAAY",
        "YAAWAAWWWWWWWWAAWAAY",
        "YAAWAAWWWWWWWWAAWAAY",
        "YAAAWAAWWWWWWAWAAWAY",
        ".YAAWAWWYYYYWWWAWAY.",
        ".YAAWAAWWWWWWAAWAAY.",
        "..YAAWWAAAAAAWWAAY..",
        "...YAAAWWWWWWAAAY...",
        "....YYAAAAAAAAYY....",
        "......YYYYYYYY......",
        "....................",
        "....................",
    ]
    save_sprite(out / "portal_1.png", portal_1, CRYPT_PALETTE)
    save_sprite(out / "portal_2.png", portal_2, CRYPT_PALETTE)

    crypt_graphs = [
        (1, "floor_stone", (8, 8)),
        (2, "floor_moss", (8, 8)),
        (3, "wall_brick", (8, 8)),
        (4, "wall_pillar", (8, 8)),
        (10, "hero_1", (8, 8)),
        (11, "hero_2", (8, 8)),
        (20, "brazier_off", (8, 8)),
        (21, "brazier_on_1", (8, 8)),
        (22, "brazier_on_2", (8, 8)),
        (30, "crystal_cyan", (6, 6)),
        (31, "crystal_emerald", (6, 6)),
        (32, "crystal_gold", (6, 6)),
        (40, "wisp_1", (7, 7)),
        (41, "wisp_2", (7, 7)),
        (50, "bolt_1", (5, 5)),
        (51, "bolt_2", (5, 5)),
        (60, "portal_1", (10, 10)),
        (61, "portal_2", (10, 10)),
    ]
    atlas = {
        "version": "1.0",
        "name": "lumen_crypt_sprites",
        "graphs": [
            {
                "id": gid,
                "alias": alias,
                "image": f"{alias}.png",
                "control_points": [{"id": 0, "x": cx, "y": cy}],
            }
            for gid, alias, (cx, cy) in crypt_graphs
        ],
    }
    (out / "atlas.json").write_text(json.dumps(atlas, indent=2) + "\n", encoding="utf-8")

    # Retro WAV SFX
    write_wav(
        sfx_out / "flare.wav",
        synth_sweep(0.14, 920.0, 340.0, wave_type="triangle", volume=0.50, decay_power=1.6),
    )
    write_wav(
        sfx_out / "ignite.wav",
        synth_sweep(0.24, 180.0, 520.0, wave_type="saw", volume=0.45, decay_power=1.3, vibrato_hz=28.0, vibrato_depth=40.0),
    )
    write_wav(
        sfx_out / "crystal.wav",
        synth_arpeggio(
            [(587.3, 0.05), (880.0, 0.05), (1174.7, 0.08), (1568.0, 0.12)],
            wave_type="triangle",
            volume=0.52,
            harmonic=True,
        ),
    )
    write_wav(
        sfx_out / "banish.wav",
        synth_sweep(0.22, 680.0, 140.0, wave_type="square", volume=0.48, duty=0.25, decay_power=1.4),
    )
    write_wav(
        sfx_out / "hurt.wav",
        synth_sweep(0.22, 240.0, 85.0, wave_type="saw", volume=0.58, decay_power=1.5),
    )
    write_wav(
        sfx_out / "portal.wav",
        synth_arpeggio(
            [(440.0, 0.07), (554.4, 0.07), (659.3, 0.07), (880.0, 0.14), (1108.7, 0.18)],
            wave_type="triangle",
            volume=0.56,
            harmonic=True,
        ),
    )


def main() -> None:
    generate_shmup_sprites()
    generate_platformer_sprites()
    generate_shmup_sfx()
    generate_platformer_sfx()
    generate_platformer_25d_assets()
    generate_dungeon_3d_assets()
    generate_lumen_crypt_assets()
    print(
        "Generated pixel-art PNG sprites, retro WAV SFX, and binary .glb 3D assets for "
        "shmup_demo, platformer_demo, platformer_25d_demo, dungeon_3d_demo, and lumen_crypt_demo."
    )


if __name__ == "__main__":
    main()
