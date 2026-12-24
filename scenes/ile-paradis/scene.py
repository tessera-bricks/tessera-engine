#!/usr/bin/env python3
"""Paradise island | family: OPEN, REALISTIC.
A small round sandy island in the ocean: the model is in the middle, on the sand, surrounded by palms, bushes,
a few rocks at the water's edge and shells. No new engine feature: the ground is flat and dry up to the radius
`ISLAND["radius"]` (water.hole), then the seabed drops (water.seabed); small bumps (relief) shape the coast.
Budget: full = 0 solids, 4 scatter (14 palms + 60 bushes + 14 rocks + 500 shells), 2 lights;
light = 0 / 4 (8 + 24 + 8 + 150) / 2; min = 0 / 0 / 1.
Writes scene.json, scene.light.json, scene.min.json.
"""
import sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from stagelib import *

THEME = "ile-paradis"

# Colours (scatter and water show 2 to 3 times brighter: hence very dark).
SAND = "#ffe6ae"
SEA = "#02625f"                                    # turquoise
ZENITH, HORIZON = "#2f74c9", "#bfe0ee"
PALM_COLORS = ["#14380a", "#1a4710", "#215214", "#0f2c08"]
BUSH_COLORS = ["#0b2408", "#143a0e", "#1f4d12", "#2e5f18"]
STONE_COLORS = ["#2b271f", "#3c362b", "#514939", "#665b47"]
SHELL_COLORS = ["#8a7f68", "#9c8a72", "#776a55", "#a89a82"]

# --- Settings (model radii) --------------------------------------------------------------------------
MAP_RADIUS = 45
ISLAND = dict(radius=4.2, flat=1.7, relief=0.45, relief_scale=1.7)    # radius = dry sand; flat = perfectly level area under the model; relief = bumps (uneven coast)
SEA_LEVEL = dict(level=-0.08, seabed=0.7, variation=0.8, roughness=0.1, wave_height=0.09, wave_scale=3.0, wave_phase=0.0, calm=0.8, foam=0.6, shore_foam=0.15)
VEG = dict(inner=2.0, palms=14, palm_size=1.7, bushes=60, rocks=14, shells=500)
FOG = dict(start=0.45, end=0.92, density=1.0, color="#bcdcea", relative=True)
SUN_AZ, SUN_EL = 35, 46

def params():
    I, S, V = ISLAND, SEA_LEVEL, VEG
    return [
        *common_params(sun=(SUN_AZ, SUN_EL)),
        param("water_hole", "Island: size", 2, 10, I["radius"], ["ground/water/hole", ("scatter/palms/max_radius", 1.0, -0.1), ("scatter/bushes/max_radius", 1.0, 0.1),
              ("scatter/rocks/min_radius", 1.0, -0.4), ("scatter/rocks/max_radius", 1.0, 0.7), ("scatter/shells/max_radius", 1.0, 0.2)], group="Island", unit="r"),
        param("relief_bumps", "Irregular coast (bumps)", 0, 1.2, I["relief"], ["ground/relief"], group="Island", unit="r"),
        param("veg_palms", "Palm trees: density", 0, 60, V["palms"], ["scatter/palms/count"], group="Vegetation"),
        param("veg_palm_size", "Palm trees: height", 0.6, 3.5, V["palm_size"], ["scatter/palms/size"], group="Vegetation", unit="r"),
        param("veg_bushes", "Bushes: density", 0, 250, V["bushes"], ["scatter/bushes/count"], group="Vegetation"),
        param("veg_rocks", "Rocks: density", 0, 80, V["rocks"], ["scatter/rocks/count"], group="Vegetation"),
        param("veg_shells", "Shells: density", 0, 2000, V["shells"], ["scatter/shells/count"], group="Vegetation"),
        param("veg_inner", "Vegetation: clear radius around the model", 1, 6, V["inner"], ["scatter/palms/min_radius", "scatter/bushes/min_radius"], group="Vegetation", unit="r"),
        param("water_level", "Sea: level (higher = smaller island)", -0.4, -0.01, S["level"], ["ground/water/level"], group="Water", unit="r"),
        param("water_wave_height", "Swell: height", 0, 0.4, S["wave_height"], ["ground/water/wave_height"], group="Water", unit="r"),
        param("water_wave_phase", "Swell: travel (animate it to move the sea)", 0, 60, S["wave_phase"], ["ground/water/wave_phase"], group="Water", unit="r"),
        param("water_foam", "Foam on the crests", 0, 1, S["foam"], ["ground/water/foam"], group="Water"),
        param("water_shore_foam", "Foam on the shore", 0, 0.4, S["shore_foam"], ["ground/water/shore_foam"], group="Water", unit="r"),
        param("water_variation", "Sea: blue / black shades", 0, 1.5, S["variation"], ["ground/water/variation"], group="Water", advanced=True),
        param("water_roughness", "Sea: gloss (0 = mirror)", 0, 1, S["roughness"], ["ground/water/roughness"], group="Water", advanced=True),
    ]

def build(level):
    I, S, V = ISLAND, SEA_LEVEL, VEG
    sun_light = sun(SUN_AZ, SUN_EL, color="#fff1d4", intensity=2.9)
    sky = sky_clouds(zenith=ZENITH, horizon=HORIZON, sun_azimuth=SUN_AZ, sun_elevation=SUN_EL, coverage=0.28, cloud_scale=0.8,
                     sun_color="#fff6e0", ground="#7fa8ac", haze=0.12)
    if level == "min":
        return scene(lighting=[sun_light], sky=sky_gradient(ZENITH, HORIZON, "#bcdcea"),
                     ground=ground(tex(SAND, roughness=0.95), size=ISLAND["radius"], flat_radius=2.0, seed=11), exposure=1.0, environment_intensity=0.7)
    full = level == "full"
    # A shaped relief of zero depth: only this path of the engine digs the seabed into the mesh (a plain ground
    # ignores it, and the sand would cover the sea). All its colours are those of the sand.
    flat_style = canyon([SAND] * 3, SAND, SAND, depth=0.0, floor_width=3.0, slope_width=4.0, meander=0.0, steps=1, bench=0.0, strata_height=1.0, gain=1.0, roughness=0.0)
    floor = ground(tex("#fff4d6", "dirt", tile_size=700, bump=0.35, roughness=0.97, anti_tiling=True), size=MAP_RADIUS, flat_radius=I["flat"], horizon=True, seed=11, style=flat_style,
                   relief=I["relief"], relief_scale=I["relief_scale"], variation=0.25, ao=0.5 if full else 0.3, self_shadow=0.5 if full else 0.2, fog=fog(**FOG),
                   water={**water(level=S["level"], color=SEA, roughness=S["roughness"], hole=I["radius"], variation=S["variation"]),
                          **{k: S[k] for k in ("wave_height", "wave_scale", "wave_phase", "calm", "foam", "shore_foam", "seabed")}})
    R = I["radius"]
    return scene(
        lighting=[hemisphere("#c4e2fa", "#c9b48a", intensity=0.55), sun_light], sky=sky, ground=floor,
        scatter=[scatter("palm", V["palms"] if full else 8, PALM_COLORS, size=V["palm_size"], size_var=0.35, width=0.4, seed=8, min_gap=0.9, min_radius=V["inner"], max_radius=R - 0.1, id="palms"),
                 scatter("bush", V["bushes"] if full else 24, BUSH_COLORS, size=0.28, size_var=0.55, width=1.6, seed=7, min_gap=0.25, min_radius=V["inner"], max_radius=R + 0.1, id="bushes"),
                 scatter("boulder", V["rocks"] if full else 8, STONE_COLORS, size=0.3, size_var=0.8, seed=9, min_gap=0.5, min_radius=R - 0.4, max_radius=R + 0.7, id="rocks"),
                 scatter("pebble", V["shells"] if full else 150, SHELL_COLORS, size=0.03, size_var=0.9, seed=29, min_gap=0.05, min_radius=1.2, max_radius=R + 0.2, id="shells")],
        exposure=1.0, environment_intensity=0.75, params=params())

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    for level, name in (("full", "scene.json"), ("light", "scene.light.json"), ("min", "scene.min.json")):
        (here / name).write_text(json.dumps(build(level), indent=1) + "\n")
        print(THEME, level, "->", name)
