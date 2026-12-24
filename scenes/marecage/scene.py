#!/usr/bin/env python3
"""Swamp | family: OPEN, REALISTIC.
Inspired by image_inspiration/nathan-ziemanski-hjW4o5XfCzc-unsplash.jpg: a tropical gorge in the early morning. Floor of black-grey basalt,
walls covered with bright green canopy (benches of the relief = vegetation), almost white sky, thick yellow-green mist, warm back light.
Limits of the engine: the water is an opaque glossy plane that only shows in the hollows (ponds, streams), and there is no foliage
texture. Palms (`palm`) and broadleaf trees (`tree`) are meshes; bushes = green `boulder`, basalt = dark `boulder`.
The scene is built by tools/canyon_decor.py (shared by the canyon settings): this file only holds the theme.
`canyon` terrain set as a narrow valley. Budget: full = 0 solids, 4 scatter (140 + 26 palms + 34 trees + 60), 2 lights; light = 0 / 4 (45 + 9 + 12 + 20) / 2; min = 0 / 0 / 1.
Writes scene.json, scene.light.json, scene.min.json.
"""
import json, sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from canyon_decor import *

THEME = "marecage"

# Colours read from the photo (palette.json: basalt #565852, bush #406d26, canopy #344227, misty crest #c6c9a5), greens a little brighter.
STRATA = ["#2a7a1c", "#1a5214", "#3f9a22", "#1f3a1a", "#348a20", "#22581a", "#4aa828"]   # dense canopy + a little dark rock
BASALT, GREEN = "#3c403d", "#3a9a1e"                                                      # rocky floor / benches = vegetation
ZENITH, HORIZON, HAZE = "#e4ead8", "#f3f2d8", "#e6e8c6"                                    # almost white sky, pale yellow fog

# --- Settings (model radii) --------------------------------------------------------------------------
MAP_RADIUS = 30
MOUNTAINS = dict(
    distance=9.0,     # radius of the inner plain (range) or half width of the gorge (valley)
    slope=6.0,        # horizontal run of the walls
    height=6.0,       # height: a low jungle, hills rather than mountains
    roughness=1.5,    # unevenness
    steps=9,          # benches (vegetation) in the walls
    meander=6.5,      # winding: the range undulates a lot
    shape=2, opening=108, opening_dir=0, crest=3.5,     # 0 valley, 1 ring, 2 "C" range: here covering 70 % of the circle (opening 30 % = 108 deg)
    warp=1.6, ridge=0.45, terracing=0.4,                # organic relief
)
WATER = dict(level=0.03, color="#0a3a38", roughness=0.35, hole=3.2, variation=1.1)   # water: ponds and streams in the hollows of the floor
# Waterfalls: angle round the model (0 = camera's side, toward +X), share of the starting height, width at the foot, foam, flow.
# The main one faces the default camera (camera.env: YAW_T=4 looks toward angle 180).
FALLS = [
    dict(id="cascade", angle=186, top=0.88, width=1.6, foam=0.75, flow=0.0, pool=1.1, seed=3),
    dict(id="cascade2", angle=146, top=0.8, width=0.9, foam=0.6, flow=0.0, pool=0.7, seed=9),
]
FOG = dict(start=0.5, end=0.92, density=1.0, color="#e2e6c2", relative=True)   # fog relative to the map: hides the horizon and the edge, far from the model
SUN_AZ, SUN_EL = -40, 34         # warm back light; same direction for the sky and the directional light
# Trail: hidden by default in the swamp, switched on from the panel (its gravel comes with it).
TRAIL = dict(enabled=False, angle=0.0, from_model=False, moss=1.0, length=45.0, width=1.5, meander=3.0, wave=14.0, clear=0.6, rough=0.2, level=0.5, shoulder=0.2)
GRAVEL = 800
GRAVEL_SHADES = ["#16140f", "#26231c", "#3a352c"]

DECOR = dict(
    sun=(SUN_AZ, SUN_EL), sun_light=dict(color="#fff0c4", intensity=3.4),
    hemisphere=dict(sky="#e6f0d0", ground="#4a6a30", intensity=0.55),
    sky=dict(zenith=ZENITH, horizon=HORIZON, coverage=0.12, cloud_scale=0.8, sun_color="#fff3c8", ground="#6a8a40", haze=0.6, sun_glow=1.6),
    haze=HAZE,
    map_radius=MAP_RADIUS, mountains=MOUNTAINS, fog=FOG, seed=21, water=WATER,
    canyon=dict(strata=STRATA, floor=BASALT, dust=GREEN, bench=0.55, strata_height=1.1, gain=1.6),
    texture=dict(color="#8f938e", procedural="dirt", tile_size=600, bump=1.0, roughness=0.9, anti_tiling=True),
    stones=dict(full=70, light=25, size=0.07, color="#1c1e1d", max_radius=18), light_steps=6, ao=(0.9, 0.5), shadow=(0.75, 0.4),
    trail=dict(TRAIL, color="#5a4630"), trail_gravel=GRAVEL,
    falls=FALLS,
    groups=[
        # bushes and tufts: round green boulders, many and of very different sizes. Very dark colours: the lighting (sun + tone mapping) brightens them 2 to 3 times.
        group("bushes", "boulder", 140, 45, ["#0e2c0a", "#133510", "#091d06", "#18400f", "#0f2e0b"], 0.45, size_var=0.8, seed=6, min_radius=4.0, max_radius=20, min_gap=0.5),
        # palms (curved trunk, drooping fronds) and broadleaf trees
        group("palms", "palm", 26, 9, ["#123c0b", "#174610", "#0e3008"], 1.9, size_var=0.4, width=0.36, seed=11, min_radius=4.5, max_radius=19, min_gap=1.6),
        group("trees", "tree", 34, 12, ["#0b2607", "#0f3009", "#081d05", "#12360b"], 1.5, size_var=0.45, width=0.85, seed=13, min_radius=5.0, max_radius=20, min_gap=1.8),
        # black basalt at the bottom of the gorge
        group("rocks", "boulder", 60, 20, ["#16181a", "#101214", "#1f2224"], 0.55, size_var=0.7, seed=8, min_radius=3.0, max_radius=12, min_gap=0.6),
    ],
    # props this setting does not have (count 0): add them from "Placed props"
    palettes=dict(gravel=GRAVEL_SHADES, conifers=["#0c2410", "#102e14", "#081a0b"]),
    min=dict(color=GREEN, roughness=0.95, size=20),
    environment=(0.8, 0.8),
)

if __name__ == "__main__":
    run(THEME, DECOR, __file__)
