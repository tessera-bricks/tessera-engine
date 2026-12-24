#!/usr/bin/env python3
"""Tundra desert | family: OPEN, REALISTIC.
Tundra version of desert, same level of parameters (same ids and settings): ground of moss and greenish lichen, glacial valley with
stony grey rock walls (grey strata, green-brown benches), mossy granite blocks, cold waterfalls, mossy dirt trail,
cloudy blue-grey sky, cold low light, grey-green mist.
Budget: full = 0 solids, 2 scatter (70 rocks + 900 gravel), 2 lights, 2 waterfalls; light = 0 / 2 (24 + 360) / 2 (1 waterfall); min = 0 / 0 / 1.
The scene is built by tools/canyon_decor.py (shared by the canyon settings): this file only holds the theme.
Writes scene.json, scene.light.json, scene.min.json.
"""
import json, sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from canyon_decor import *

THEME = "desert-toundra"

# Tundra palette: banded grey rock, floor of moss and lichen, greenish benches.
STRATA = ["#5c5f62", "#45494d", "#6c6c64", "#33363a", "#50554b", "#3e4238", "#76786f"]   # grey granite / slate / green-brown
EARTH, DUST = "#7f8c4c", "#6c7c40"                                                          # mossy floor / lichen on the benches
ZENITH, HORIZON = "#7f9bb8", mix("#c9d2d2", "#b8c4b6", 0.5)                                # blue-grey -> green-grey veil
HAZE = "#c2ccbe"

# --- Settings (model radii) --------------------------------------------------------------------------
MAP_RADIUS = 45
MOUNTAINS = dict(
    distance=11.5,     # half width of the valley's flat floor: distance from the model to the walls
    slope=9.0,         # horizontal run of the walls: gentle slope (large) or steep (small)
    height=12.0,      # height of the mountains
    roughness=1.5,    # unevenness of the crests and walls
    steps=11.5,          # benches (lichen) in the walls
    meander=6.5,      # the canyon winds away from the model
    # shape of the relief: 0 valley, 1 ring of mountains, 2 "C" range (open on the camera's side)
    shape=0, opening=110, opening_dir=0, crest=3.0,
    # less repetitive: slow warping of the relief, sharp crests, share of the terraces kept
    warp=1.8, ridge=0.45, terracing=0.35,
)
# Rocks: sandstone blocks on the ground (boulders), set like the drifts of desert-arctic: count, size, shape, heading.
ROCKS = dict(count=80, size=0.7, size_var=0.8, inner=5.0, outer=30.0, snow=0.3,
             stretch=1.4, flat=0.85,         # stretch (1 = round) and relative height (1 = usual)
             heading=0, heading_var=0.8,    # heading of the long side (deg, 0 = camera's side) and spread (0 = all aligned)
             tilt=6)                        # maximum tilt (deg)
FOG = dict(start=0.72, end=0.87, density=0.37, color="#a9b6a2", relative=True)   # fog relative to the map: hides the horizon and the edge, far from the model
# Waterfalls (with the relief): a thread of water in the canyon walls, as in the mountain valley. Angle: 0 = camera's side, the walls are around +/-90.
FALLS = [
    dict(id="cascade", angle=118, top=0.9, width=1.2, foam=0.6, flow=0.0, pool=0.7, length=7.0, color="#06222a", seed=3),
    dict(id="cascade2", angle=300, top=0.85, width=0.8, foam=0.6, flow=0.0, pool=0.8, length=15.0, color="#06222a", seed=9),
]
# Dirt trail (as in the jungle) following the canyon through the centre, with gravel on it.
TRAIL = dict(angle=0.0, from_model=False, moss=0.7, length=65.0, width=1.5, meander=3.0, wave=14.0, clear=0.6, rough=0.2, level=0.5, shoulder=0.2)
GRAVEL = 800
MAP_GRAVEL = 600   # gravel laid on the map (the trail has its own: trail_gravel)
SUN_AZ, SUN_EL = -35, 17         # low golden light; same direction for the sky and the directional light
TINT, SHADES = split_tint(["#262826", "#30322e", "#1c1e1c", "#2c3226"])     # the group's colour (a single picker) and its shades

GRAVEL_SHADES = ["#1c1c18", "#24261f", "#14160f"]

DECOR = dict(
    sun=(SUN_AZ, SUN_EL), sun_light=dict(color="#f2eadc", intensity=2.6),
    hemisphere=dict(sky="#c4d2e0", ground="#6f7a50", intensity=0.6),
    sky=dict(zenith=ZENITH, horizon=HORIZON, coverage=0.5, cloud_scale=0.9, sun_color="#f6eedc", ground="#6f7a50", haze=0.35),
    haze=HAZE,
    map_radius=MAP_RADIUS, mountains=MOUNTAINS, fog=FOG, seed=12,
    canyon=dict(strata=STRATA, floor=EARTH, dust=DUST, bench=0.5, strata_height=0.9, gain=1.0),
    texture=dict(color="#b4c088", procedural="dirt", tile_size=320, bump=1.1, roughness=0.95, anti_tiling=True),
    ground=dict(relief=0.5, relief_scale=4.5, variation=0.7),
    stones=dict(full=70, light=24, size=0.07, color="#5f625a", max_radius=20), light_steps=5, ao=(0.85, 0.5), shadow=(0.7, 0.35),
    trail=dict(TRAIL, color="#9a8a62"), trail_gravel=GRAVEL,
    falls=FALLS,
    groups=[
        group("rocks", "boulder", ROCKS["count"], 24, SHADES, ROCKS["size"], size_var=ROCKS["size_var"], seed=4,
              min_radius=ROCKS["inner"], max_radius=ROCKS["outer"], min_gap=0.8, snow=ROCKS["snow"], snow_color="#7f8f58", tint=TINT,
              stretch=ROCKS["stretch"], flat=ROCKS["flat"], heading=ROCKS["heading"], heading_var=ROCKS["heading_var"], tilt=ROCKS["tilt"]),
        group("trail_gravel", "pebble", GRAVEL, int(GRAVEL * 0.4), GRAVEL_SHADES, 0.05, size_var=0.9, seed=23, min_gap=0.05, on_trail=True, keep_off_trail=False),
        group("gravel", "pebble", MAP_GRAVEL, int(MAP_GRAVEL * 0.4), GRAVEL_SHADES, 0.08, size_var=0.9, seed=29, min_gap=0.06, min_radius=2.8, max_radius=16.0),
    ],
    # vegetation this setting does not have (count 0): add it from "Placed props"
    palettes=dict(gravel=GRAVEL_SHADES,
                  conifers=["#17240f", "#1d2c14", "#111c0b"],
                  trees=["#1c2a10", "#243314", "#15210c"],
                  palms=["#1c2e10", "#243814", "#15230b"],
                  bushes=["#283018", "#323a1e", "#1e2512"]),
    min=dict(color=EARTH, roughness=0.95, size=22),
    environment=(0.8, 0.8),
)

if __name__ == "__main__":
    run(THEME, DECOR, __file__)
