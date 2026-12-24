#!/usr/bin/env python3
"""Arctic desert | family: OPEN, REALISTIC.
Inspired by image_inspiration/desert-arctic-01.jpg: a frozen fjord at dusk. Flat steel-blue frozen lake in the foreground,
dark mountains dusted with blue-white snow, clear sky from grey lavender to pale pink at the horizon, cold low light,
pinkish mist. The moon of the photo cannot be reproduced (the procedural sky only has a sun).
`canyon` terrain set as a fjord: wide flat floor (ice), snowy walls (benches = snow). Sparse snowy boulders.
Budget: full = 0 solids, 2 scatter (50 drifts + 900 chips), 2 lights, 2 waterfalls; light = 0 / 2 (18 + 360) / 2 (1 waterfall); min = 0 / 0 / 1.
Same level of parameters as desert (its arid counterpart): relief, snow dunes, drifts, ice falls, trail.
The scene is built by tools/canyon_decor.py (shared by the canyon settings): this file only holds the theme.
Writes scene.json, scene.light.json, scene.min.json.
"""
import json, sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from canyon_decor import *

THEME = "desert-arctic"

# Colours read from the photo (palette.json): lake #6496ba, mountains #557ba6 / #336087, sky #c8cfd6 -> horizon #bea3b9.
STRATA = ["#c9d9ea", "#6f97c2", "#a4bfdc", "#4a7aa8", "#b9cde2", "#587fa8"]     # pale snow / dark bluish rock
ICE, SNOW = "#3f78aa", "#e4edf6"                                                 # floor of the frozen lake / snow on the benches
ZENITH, HORIZON = "#b8c4d8", mix("#e3adc0", "#c8c0d0", 0.35)                       # grey lavender -> pale pink
HAZE = "#d4b4c8"

# --- Settings (model radii) --------------------------------------------------------------------------
MAP_RADIUS = 45
MOUNTAINS = dict(
    distance=11.5,     # half width of the frozen lake (flat floor): distance from the model to the mountains
    slope=9.0,        # horizontal run of the walls: gentle slope (large) or steep (small)
    height=12.0,      # height of the mountains
    roughness=1.5,    # unevenness of the crests and walls
    steps=11.5,          # benches (snow) in the walls
    meander=6.5,      # the fjord winds away from the model
    # shape of the relief: 0 valley, 1 ring of mountains, 2 "C" range (open on the camera's side)
    shape=0, opening=110, opening_dir=0, crest=3.0,
    # less repetitive: slow warping of the relief, sharp crests, share of the terraces kept
    warp=2.0, ridge=0.5, terracing=0.35,
)
# Drifts: blocks of ice and snow on the ground (blue-white boulders), set like the icebergs of ocean-arctic, plus shape and orientation.
DRIFTS = dict(count=50, size=0.5, size_var=0.7, inner=5.0, outer=30.0, snow=0.55,
              stretch=1.6, flat=0.8,        # stretch (1 = round) and relative height (1 = usual)
              heading=0, heading_var=0.45,  # heading of the long side (deg, 0 = camera's side) and spread (0 = all aligned)
              tilt=8)                       # maximum tilt (deg)
# Ice falls (with the relief): frozen water, deep almost black blue, very little foam, in the walls of the fjord. Angle: 0 = camera's side.
FALLS = [
    dict(id="cascade", angle=118, top=0.9, width=1.1, foam=0.35, flow=0.0, pool=0.7, length=7.0, color="#020c1a", seed=3),
    dict(id="cascade2", angle=300, top=0.85, width=0.8, foam=0.3, flow=0.0, pool=0.8, length=15.0, color="#020c1a", seed=9),
]
# Trail packed in the snow (starts at the model), with ice chips on it.
TRAIL = dict(angle=0.0, from_model=False, moss=0.0, length=65.0, width=1.5, meander=3.0, wave=14.0, clear=0.6, rough=0.2, level=0.5, shoulder=0.2)
GRAVEL = 800
MAP_GRAVEL = 600   # gravel laid on the map (the trail has its own: trail_gravel)
FOG = dict(start=0.72, end=0.87, density=0.37, color="#cdb3c9", relative=True)   # fog relative to the map: hides the horizon and the edge, far from the model
SUN_AZ, SUN_EL = -35, 9          # low light; same direction for the sky and the directional light
TINT, SHADES = split_tint(["#4f5d73", "#66758c", "#3e4a5e"])     # the group's colour (a single picker) and its shades

GRAVEL_SHADES = ["#10223a", "#182c46", "#0c1a2e"]

DECOR = dict(
    sun=(SUN_AZ, SUN_EL), sun_light=dict(color="#ffd6e4", intensity=2.2),
    hemisphere=dict(sky="#c4d4ee", ground="#7088a8", intensity=0.62),
    sky=dict(zenith=ZENITH, horizon=HORIZON, coverage=0.04, cloud_scale=0.8, sun_color="#ffd9e6", ground="#8aa0bc", haze=0.45),
    haze=HAZE,
    map_radius=MAP_RADIUS, mountains=MOUNTAINS, fog=FOG, seed=12,
    canyon=dict(strata=STRATA, floor=ICE, dust=SNOW, bench=0.55, strata_height=1.2, gain=1.3),
    texture=dict(color="#a9c6e0", procedural=None, roughness=0.3),
    ground=dict(relief=0.5, relief_scale=4.5, variation=0.7),
    stones=dict(full=50, light=18, size=0.06, color="#5d6b80", max_radius=20), light_steps=5, ao=(0.85, 0.5), shadow=(0.7, 0.35),
    trail=dict(TRAIL, color="#b4c8dc"), trail_gravel=GRAVEL,
    falls=FALLS, cascade_label="Icefall",
    groups=[
        group("drifts", "boulder", DRIFTS["count"], 18, SHADES, DRIFTS["size"], size_var=DRIFTS["size_var"], seed=4,
              min_radius=DRIFTS["inner"], max_radius=DRIFTS["outer"], min_gap=0.8, snow=DRIFTS["snow"], snow_color="#eef3f9", tint=TINT,
              stretch=DRIFTS["stretch"], flat=DRIFTS["flat"], heading=DRIFTS["heading"], heading_var=DRIFTS["heading_var"], tilt=DRIFTS["tilt"]),
        group("trail_gravel", "pebble", GRAVEL, int(GRAVEL * 0.4), GRAVEL_SHADES, 0.05, size_var=0.9, seed=23, min_gap=0.05, on_trail=True, keep_off_trail=False),
        group("gravel", "pebble", MAP_GRAVEL, int(MAP_GRAVEL * 0.4), GRAVEL_SHADES, 0.08, size_var=0.9, seed=29, min_gap=0.06, min_radius=2.8, max_radius=16.0),
    ],
    # vegetation this setting does not have (count 0): add it from "Placed props"
    palettes=dict(gravel=GRAVEL_SHADES,
                  conifers=["#14251f", "#1b2e28", "#0f1c18"],
                  trees=["#2a2f33", "#343a3f", "#202428"],
                  palms=["#1c2c24", "#24362c", "#15221c"],
                  bushes=["#2a3238", "#343d44", "#20262b"]),
    min=dict(color=ICE, roughness=0.4, size=22),
    environment=(0.8, 0.8),
)

if __name__ == "__main__":
    run(THEME, DECOR, __file__)
