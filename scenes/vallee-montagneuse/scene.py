#!/usr/bin/env python3
"""Mountain valley | family: OPEN, REALISTIC.
Inspired by image_inspiration/mountains-valley-02.jpg: a deep glacial valley, green grassy plain, walls of dark rock
(grey on the left, russet on the right), bluish mist at the far end, big clouds with gaps of blue.
The scene is built by tools/canyon_decor.py (shared by the canyon settings): this file only holds the theme.
`canyon` terrain set as a valley (benches = alpine grass through a green dust_color, strata = rock), sparse boulders and spruces,
overcast `clouds` sky. No solids.
Budget: full = 0 solids, 2 scatter (110 rocks + 70 conifers), 2 lights; light = 0 / 2 (40 + 25) / 2; min = 0 / 0 / 1.
Writes scene.json, scene.light.json, scene.min.json.
"""
import json, sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from canyon_decor import *

THEME = "vallee-montagneuse"

# Colours read from the photo (palette.json: mist #87acbf, gravel #868463, clouds #eaebec / #b7babc).
ROCK = ["#4a4f53", "#3a4044", "#5a5650", "#6f5238", "#3f4346", "#7a5a40", "#4d4a44"]   # dark grey + russet
GRASS, GRASS_SUN = "#3f6a1c", "#6f9a2a"                                                   # grass in shade / in light
ZENITH, HORIZON, HAZE = "#4f86c4", mix("#bcd2e0", "#87acbf", 0.5), "#9db9c8"
# --- Settings (everything one wants to change at a glance) -------------------------------------------
# Units: model radii, so they hold for any model.
MOUNTAINS = dict(
    distance=4.2,     # half width of the flat floor: distance from the model to the foot of the mountains
    slope=6.5,        # horizontal run of the walls: gentle slope (large) or steep (small)
    height=15.0,      # size: height of the mountains
    roughness=1.6,    # roughness: unevenness of the crests and walls
    steps=9,          # number of benches (alpine grass) in the walls
    meander=3.0,      # the valley winds away from the model
    # shape of the relief: 0 valley, 1 ring of mountains, 2 "C" range (open on the camera's side)
    shape=0, opening=110, opening_dir=0, crest=3.0,
    # less repetitive: slow warping of the relief, sharp crests, share of the terraces kept
    warp=1.2, ridge=0.35, terracing=0.65,
)
# Waterfalls: angle round the model (0 = camera's side, toward +X), the valley walls are around +/-90, the camera looks toward 180: 110-125 and 235-250 are the facing walls, further off.
FALLS = [
    dict(id="cascade", angle=118, top=0.9, width=1.5, foam=0.7, flow=0.0, pool=1.2, color="#0a2a34", seed=3),
    dict(id="cascade2", angle=246, top=0.85, width=0.9, foam=0.6, flow=0.0, pool=0.8, color="#0a2a34", seed=9),
]
FOG = dict(start=0.5, end=0.92, density=1.0, color="#a9c3d3", relative=True)   # fog relative to the map: hides the horizon and the edge, far from the model
MAP_RADIUS = 30      # radius of the disc of terrain, in model radii
SUN_AZ, SUN_EL = 20, 52          # high back light, as in the photo; same direction for the sky and the light
# Trail: hidden by default in the valley, switched on from the panel (its gravel comes with it).
TRAIL = dict(enabled=False, angle=0.0, from_model=False, moss=1.0, length=45.0, width=1.5, meander=3.0, wave=14.0, clear=0.6, rough=0.2, level=0.5, shoulder=0.2)
GRAVEL = 800
GRAVEL_SHADES = ["#2a2a24", "#34342c", "#1f1f1a"]

DECOR = dict(
    sun=(SUN_AZ, SUN_EL), sun_light=dict(color="#fff3dc", intensity=3.0),
    hemisphere=dict(sky="#bcd6f0", ground="#5f7a3a", intensity=0.5),
    sky=dict(zenith=ZENITH, horizon=HORIZON, coverage=0.72, cloud_scale=0.75, sun_color="#fff6e4", ground="#5f7a3a", haze=0.12),
    haze=HAZE,
    map_radius=MAP_RADIUS, mountains=MOUNTAINS, fog=FOG, seed=7,
    canyon=dict(strata=ROCK, floor=GRASS, dust=GRASS_SUN, bench=0.5, strata_height=1.1, gain=1.25),
    texture=dict(color="#cfd8c0", procedural="dirt", tile_size=1100, bump=0.45, roughness=0.97, anti_tiling=True),
    stones=dict(full=110, light=40, size=0.07, color="#7a7468", max_radius=18), light_steps=6, ao=(0.9, 0.5), shadow=(0.8, 0.4),
    trail=dict(TRAIL, color="#8a7a58"), trail_gravel=GRAVEL,
    falls=FALLS,
    groups=[
        group("rocks", "boulder", 110, 40, ["#6a665e", "#55524c", "#7a6a58"], 0.45, size_var=0.7, seed=3, min_radius=5.0, max_radius=20, min_gap=0.7),
        group("conifers", "conifer", 70, 25, ["#2d4a24", "#3a5a2c", "#263f20", "#4a5a30"], 1.5, size_var=0.55, seed=9, min_radius=5.5, max_radius=17, min_gap=1.3),
    ],
    # props this setting does not have (count 0): add them from "Placed props"
    palettes=dict(gravel=GRAVEL_SHADES,
                  trees=["#1c3412", "#243f17", "#16290e"],
                  palms=["#1c3a10", "#244714", "#162e0c"],
                  bushes=["#2a4018", "#34501e", "#203212"]),
    min=dict(color=GRASS, roughness=0.95, size=20),
    environment=(0.75, 0.7),
)

if __name__ == "__main__":
    run(THEME, DECOR, __file__)
