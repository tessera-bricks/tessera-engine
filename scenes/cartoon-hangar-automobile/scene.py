#!/usr/bin/env python3
"""Car hangar: a showroom hall, polished concrete floor, steel roof, strip lights, a blue band on the walls."""
import sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from stagelib import *

THEME = "cartoon-hangar-automobile"
P = palette(THEME)

WALL, WALL_LOW, STEEL, DARK = "#c9c6bb", "#8f8d85", "#3a3c40", "#1c1b1c"
BLUE, YELLOW, FLOOR = "#274a8f", "#e2b92b", "#8a867b"
H = 9.0                    # half side of the hall, in model radii
CEIL = 7.2                 # ceiling height above the floor

solids = []
# Ceiling and steel roof frame.
solids.append(box("ceiling", [0, CEIL + 0.15, 0], [2 * H + 2, 0.3, 2 * H + 2], "#55565a", roughness=0.9))
for i, x in enumerate([-7.5, -4.5, -1.5, 1.5, 4.5, 7.5]):
    solids.append(box(f"truss-x{i}", [x, CEIL - 0.3, 0], [0.22, 0.6, 2 * H], STEEL, roughness=0.5, metalness=0.5))
for i, z in enumerate([-6, 0, 6]):
    solids.append(box(f"truss-z{i}", [0, CEIL - 0.7, z], [2 * H, 0.35, 0.3], STEEL, roughness=0.5, metalness=0.5))
# Strip lights: emissive tubes between the trusses.
for i, x in enumerate([-6, -3, 0, 3, 6]):
    for j, z in enumerate([-6.5, -2.2, 2.2, 6.5]):
        solids.append(box(f"strip-{i}-{j}", [x, CEIL - 0.85, z], [0.35, 0.07, 3.4], "#f4f1e6", roughness=0.3, emissive=5.0))
# Columns along the side walls.
for i, z in enumerate([-7, -3.5, 0, 3.5, 7]):
    for sx in (-1, 1):
        solids.append(box(f"col-{sx}-{i}", [sx * (H - 0.35), CEIL / 2, z], [0.6, CEIL, 0.6], WALL_LOW, roughness=0.8))
# Back wall: roller doors, a blue brand band above the wainscot.
for i, x in enumerate([-5.5, 0, 5.5]):
    solids.append(box(f"door-{i}", [x, 2.3, -H + 0.12], [4.2, 4.6, 0.2], "#8d9298", roughness=0.45, metalness=0.55))
    for k in range(9):
        solids.append(box(f"door-{i}-rib{k}", [x, 0.4 + k * 0.5, -H + 0.26], [4.2, 0.05, 0.08], "#6e747a", roughness=0.5, metalness=0.5))
solids.append(box("band-back", [0, 5.3, -H + 0.08], [2 * H, 0.8, 0.12], BLUE, roughness=0.6))
solids.append(box("band-left", [-H + 0.08, 5.3, 0], [0.12, 0.8, 2 * H], BLUE, roughness=0.6))
solids.append(box("band-right", [H - 0.08, 5.3, 0], [0.12, 0.8, 2 * H], BLUE, roughness=0.6))
solids.append(box("band-front", [0, 5.3, H - 0.08], [2 * H, 0.8, 0.12], BLUE, roughness=0.6))
wall_tex = tex(WALL, "concrete", tile_size=340, bump=0.35, roughness=0.8)
walls = [wall(f"wall-{s}", s, wall_tex, width=2 * H + 1, height=CEIL, distance=H, cove=0.0) for s in ("back", "front", "left", "right")]

# Wall washers: a spot from the ceiling toward each wall, as a showroom would have.
washers = [spot(f"wash-{n}", [0.45 * H * dx, CEIL - 1.2, 0.45 * H * dz], [0.97 * H * dx, 2.4, 0.97 * H * dz], angle=52, penumbra=1.0,
                color="#fff6e8", intensity=5.5) for n, dx, dz in (("n", 0, -1), ("s", 0, 1), ("w", -1, 0), ("e", 1, 0))]

state = scene(
    lighting=[
        ambient(0.45, color="#f2eee4"),
        hemisphere("#f6f3ea", "#8a867b", intensity=0.45),
        spot("key", [-3.0, CEIL - 1.2, 3.2], [0, 0, 0], angle=32, penumbra=0.7, color="#fff4e2", intensity=7.0, shadow=True),
        spot("fill", [4.0, CEIL - 1.2, 2.0], [0, 0, 0], angle=40, penumbra=0.9, color="#eef2ff", intensity=3.0),
        spot("back", [0.5, CEIL - 1.2, -4.0], [0, 0.2, 0], angle=34, penumbra=0.8, color="#ffffff", intensity=3.5),
    ] + washers,
    sky=sky_color(DARK),
    ground=ground(
        tex(FLOOR, None, tile_size=400, bump=0.0, roughness=0.22),
        size=H + 0.6, shape="square", reflection=0.32, reflection_blur=1.4),
    walls=walls,
    solids=solids,
    exposure=1.0,
    environment_intensity=0.35,
)
write(THEME, state)
