#!/usr/bin/env python3
"""Desert (arid land) | family: OPEN, REALISTIC.
Ochre ground with dunes, canyon with terraced strata of red-brown sandstone, rocks, waterfalls, dirt trail, clear sky with a warm veil,
low golden light, sandy mist. Same level of parameters as desert-arctic (its glacier counterpart). Replaces the former desert written in Rust (dunes only).
Budget: full = 0 solids, 2 scatter (70 rocks + 900 gravel), 2 lights; light = 0 / 2 (24 + 360) / 2; min = 0 / 0 / 1.
The scene is built by tools/canyon_decor.py (shared by the canyon settings): this file only holds the theme.
Writes scene.json, scene.light.json, scene.min.json.
"""
import json, sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from canyon_decor import *

THEME = "desert"

# Arid palette: banded red-brown sandstone, ochre earth floor, pale dust on the benches.
STRATA = ["#b07a52", "#8f5a3a", "#c99466", "#6e4228", "#a56b47", "#7a4f38", "#d2a070"]   # ochre / rust / brown sandstone
EARTH, DUST = "#b88a5c", "#dcc196"                                                          # earth floor / dust on the benches
ZENITH, HORIZON = "#5f8fc4", mix("#f2d8b4", "#e8c9a0", 0.4)                                # dry blue -> warm veil
HAZE = "#ecd0a8"

# --- Settings (model radii) --------------------------------------------------------------------------
MAP_RADIUS = 45
MOUNTAINS = dict(
    distance=11.5,     # half width of the canyon's flat floor: distance from the model to the walls
    slope=9.0,         # horizontal run of the walls: gentle slope (large) or steep (small)
    height=12.0,      # height of the canyon walls
    roughness=1.5,    # unevenness of the crests and walls
    steps=11.5,          # benches (dust) in the walls
    meander=6.5,      # the canyon winds away from the model
    # shape of the relief: 0 valley, 1 ring of mountains, 2 "C" range (open on the camera's side)
    shape=0, opening=110, opening_dir=0, crest=3.0,
    # less repetitive: slow warping of the relief, sharp crests, share of the terraces kept
    warp=1.4, ridge=0.2, terracing=0.75,
)
# Rocks: sandstone blocks on the ground (boulders), set like the drifts of desert-arctic: count, size, shape, heading.
ROCKS = dict(count=70, size=0.6, size_var=0.8, inner=5.0, outer=30.0, snow=0.15,
             stretch=1.3, flat=0.9,         # stretch (1 = round) and relative height (1 = usual)
             heading=0, heading_var=0.8,    # heading of the long side (deg, 0 = camera's side) and spread (0 = all aligned)
             tilt=6)                        # maximum tilt (deg)
FOG = dict(start=0.72, end=0.87, density=0.37, color="#e6cba6", relative=True)   # fog relative to the map: hides the horizon and the edge, far from the model
# Waterfalls (with the relief): a thread of water in the canyon walls, as in the mountain valley. Angle: 0 = camera's side, the walls are around +/-90.
FALLS = [
    dict(id="cascade", angle=118, top=0.9, width=1.2, foam=0.7, flow=0.0, pool=0.7, length=7.0, color="#0a2a34", seed=3),
    dict(id="cascade2", angle=300, top=0.85, width=0.8, foam=0.6, flow=0.0, pool=0.8, length=15.0, color="#0a2a34", seed=9),
]
# Dirt trail (as in the jungle) following the canyon through the centre, with gravel on it.
TRAIL = dict(angle=0.0, from_model=False, moss=0.1, length=65.0, width=1.5, meander=3.0, wave=14.0, clear=0.6, rough=0.2, level=0.5, shoulder=0.2)
GRAVEL = 800
MAP_GRAVEL = 600   # gravel laid on the map (the trail has its own: trail_gravel)
SUN_AZ, SUN_EL = -35, 26         # low golden light; same direction for the sky and the directional light
TINT, SHADES = split_tint(["#4a2e1e", "#5c3a26", "#3a2418", "#523620"])     # the group's colour (a single picker) and its shades

GRAVEL_SHADES = ["#2e2016", "#3a2a1c", "#241912"]

DECOR = dict(
    sun=(SUN_AZ, SUN_EL), sun_light=dict(color="#ffe2bc", intensity=3.2),
    hemisphere=dict(sky="#cfd8e8", ground="#a07850", intensity=0.55),
    sky=dict(zenith=ZENITH, horizon=HORIZON, coverage=0.12, cloud_scale=0.8, sun_color="#ffeccc", ground="#a07850", haze=0.22),
    haze=HAZE,
    map_radius=MAP_RADIUS, mountains=MOUNTAINS, fog=FOG, seed=12,
    canyon=dict(strata=STRATA, floor=EARTH, dust=DUST, bench=0.5, strata_height=0.9, gain=1.4),
    texture=dict(color="#d8b88a", procedural="dirt", tile_size=320, bump=1.0, roughness=0.95, anti_tiling=True),
    ground=dict(relief=0.5, relief_scale=4.5, variation=0.7),
    stones=dict(full=70, light=24, size=0.07, color="#8a5a3e", max_radius=20), light_steps=5, ao=(0.85, 0.5), shadow=(0.7, 0.35),
    trail=dict(TRAIL, color="#cfa878"), trail_gravel=GRAVEL,
    falls=FALLS,
    groups=[
        group("rocks", "boulder", ROCKS["count"], 24, SHADES, ROCKS["size"], size_var=ROCKS["size_var"], seed=4,
              min_radius=ROCKS["inner"], max_radius=ROCKS["outer"], min_gap=0.8, snow=ROCKS["snow"], snow_color="#8a6c48", tint=TINT,
              stretch=ROCKS["stretch"], flat=ROCKS["flat"], heading=ROCKS["heading"], heading_var=ROCKS["heading_var"], tilt=ROCKS["tilt"]),
        group("trail_gravel", "pebble", GRAVEL, int(GRAVEL * 0.4), GRAVEL_SHADES, 0.05, size_var=0.9, seed=23, min_gap=0.05, on_trail=True, keep_off_trail=False),
        group("gravel", "pebble", MAP_GRAVEL, int(MAP_GRAVEL * 0.4), GRAVEL_SHADES, 0.08, size_var=0.9, seed=29, min_gap=0.06, min_radius=2.8, max_radius=16.0),
    ],
    # vegetation this setting does not have (count 0): add it from "Placed props"
    palettes=dict(gravel=GRAVEL_SHADES,
                  conifers=["#1f2a14", "#27321a", "#18210f"],
                  trees=["#2a2c14", "#34351a", "#20230f"],
                  palms=["#26300f", "#303a14", "#1d270b"],
                  bushes=["#33301a", "#3e3a20", "#292613"]),
    min=dict(color=EARTH, roughness=0.95, size=22),
    environment=(0.8, 0.8),
)

if __name__ == "__main__":
    run(THEME, DECOR, __file__)
