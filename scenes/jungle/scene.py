#!/usr/bin/env python3
"""Jungle | family: OPEN, REALISTIC.
Desert-like ground (packed earth, ripples and bumps, no walls nor shaped relief); a dense RING OF VEGETATION round the model
(palms, broadleaf trees, small bushes of the same kind, all in very dark green with blacks and a few light touches);
a dirt TRAIL that starts narrow at the back, winds through the centre, and that the vegetation keeps off.
Density and ring of each group, trail, relief and waterfalls (hidden by default): all adjustable from the panel.
The scene is built by tools/canyon_decor.py (shared by the canyon settings): this file only holds the theme.
Budget: full = 0 solids, 6 scatter (55 palms + 130 trees + 420 bushes + 600 pebbles + 500 gravel + 1400 on the trail), 2 lights; light = x 0.4; min = 0 / 0 / 1.
Writes scene.json, scene.light.json, scene.min.json.
"""
import json, sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from canyon_decor import *

THEME = "jungle"

# Scatter colours show 2 to 3 times brighter: hence very dark (a dark, almost black green).
TREE_COLORS = ["#06150a", "#0b2a0e", "#12380f", "#1d4a12", "#040f06"]
PALM_COLORS = ["#0e3008", "#123c0b", "#174610", "#0a2506"]
BUSH_COLORS = ["#040f06", "#081d08", "#0f2e0b", "#1a4510", "#2a5e18"]    # from black to bright green: the contrast of dense vegetation
STONE_COLORS = ["#16140f", "#26231c", "#3a352c", "#4e4739", "#625a48"]   # pebbles and gravel: from almost black to light
SOIL = "#6a583a"                                                         # dark earth (the desert ground, darker)
ZENITH, HORIZON = "#5b98d0", "#d4e2cf"

# --- Settings (model radii) --------------------------------------------------------------------------
MAP_RADIUS = 40
GROUND = dict(relief=0.7, relief_scale=4.5, variation=0.6)       # bumps and ripples (the desert: 0.5 / 3.5 / 0.5)
CIRCLE = dict(inner=3.5, outer=22.0)                               # the ring of vegetation: 3.5 to 22 model radii
DENSITY = dict(palms=55, trees=130, bushes=420, pebbles=600, gravel=500, trail_gravel=1400)                    # how many of each group in the ring
TRAIL = dict(angle=0.0, length=46.0, width=1.6, meander=4.5, wave=15.0, clear=0.7, rough=0.8, level=0.95, shoulder=1.8)
FOG = dict(start=0.5, end=0.92, density=1.0, color="#cfe0cc", relative=True)
SUN_AZ, SUN_EL = -30, 42

# Relief and waterfalls: hidden by default (the jungle is a bumpy ground), switched on from the panel.
MOUNTAINS = dict(enabled=False, distance=11.5, slope=9.0, height=12.0, roughness=1.5, steps=11.5, meander=6.5,
                 shape=0, opening=110, opening_dir=0, crest=3.0, warp=1.6, ridge=0.45, terracing=0.4)
STRATA = ["#2a7a1c", "#1a5214", "#3f9a22", "#1f3a1a", "#348a20", "#22581a", "#4aa828"]   # walls: dense canopy + dark rock
EARTH, DUST = "#6a583a", "#3a9a1e"                                                        # valley floor / benches
FALLS = [
    dict(id="cascade", enabled=False, angle=118, top=0.9, width=1.2, foam=0.7, flow=0.0, pool=0.7, length=7.0, color="#0a2a34", seed=3),
    dict(id="cascade2", enabled=False, angle=300, top=0.85, width=0.8, foam=0.6, flow=0.0, pool=0.8, length=15.0, color="#0a2a34", seed=9),
]

def veg(id, kind, colors, size, **kw):
    """A group at the theme's density (x 0.4 at the light level)."""
    return group(id, kind, DENSITY[id], int(DENSITY[id] * 0.4), colors, size, **kw)

RING = dict(min_radius=CIRCLE["inner"], max_radius=CIRCLE["outer"])
WIDE = dict(min_radius=2.8, max_radius=CIRCLE["outer"] + 4)

DECOR = dict(
    sun=(SUN_AZ, SUN_EL), sun_light=dict(color="#fff1cc", intensity=3.0),
    hemisphere=dict(sky="#d8ecc8", ground="#3a4a2a", intensity=0.55),
    sky=dict(zenith=ZENITH, horizon=HORIZON, coverage=0.4, cloud_scale=0.9, sun_color="#fff3d0", ground="#6a8a50", haze=0.4),
    haze=HORIZON,
    map_radius=MAP_RADIUS, mountains=MOUNTAINS, fog=FOG, seed=14,
    canyon=dict(strata=STRATA, floor=EARTH, dust=DUST, bench=0.5, strata_height=1.1, gain=1.4),
    texture=dict(color=SOIL, procedural="dirt", tile_size=420, bump=1.2, roughness=0.96, anti_tiling=True),
    ground=dict(GROUND, edge_fade=0.0),
    stones=dict(full=110, light=35, size=0.08, color="#2a2c28", min_radius=3.0, max_radius=CIRCLE["outer"] + 4),
    light_steps=5, ao=(0.6, 0.3), shadow=(0.5, 0.25),
    trail=dict(TRAIL, color="#9a7e52"), trail_gravel=DENSITY["trail_gravel"],
    falls=FALLS,
    groups=[
        veg("palms", "palm", PALM_COLORS, 1.9, size_var=0.4, width=0.36, seed=11, min_gap=1.4, **RING),
        veg("trees", "tree", TREE_COLORS, 1.5, size_var=0.45, width=0.85, seed=13, min_gap=1.5, **RING),
        veg("bushes", "bush", BUSH_COLORS, 0.5, size_var=0.55, width=1.6, seed=17, min_gap=0.45, **RING),
        # pebbles over the whole ring (and a little beyond): they break up the flat ground
        veg("pebbles", "pebble", STONE_COLORS, 0.11, size_var=0.9, seed=21, min_gap=0.12, **WIDE),
        veg("gravel", "pebble", STONE_COLORS, 0.08, size_var=0.9, seed=29, min_gap=0.06, **WIDE),
        # gravel: on the trail and along its edges
        veg("trail_gravel", "pebble", STONE_COLORS, 0.07, size_var=0.9, seed=23, min_gap=0.05, on_trail=True, keep_off_trail=False),
    ],
    # props this setting does not have (count 0): add them from "Placed props"
    palettes=dict(gravel=STONE_COLORS, rocks=["#3a3c36", "#2a2c28", "#4a4a40"], conifers=["#0c2410", "#102e14", "#081a0b"]),
    min=dict(color=SOIL, roughness=0.95, size=24),
    environment=(0.8, 0.8),
)

if __name__ == "__main__":
    run(THEME, DECOR, __file__)
