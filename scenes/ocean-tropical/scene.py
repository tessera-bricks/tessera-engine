#!/usr/bin/env python3
"""Tropical ocean | family: OPEN, REALISTIC.
Open sea: the ground is the surface of the water (a glossy plane over the whole map, shades of blue and black, mist at the horizon).
An optional ISLAND, made with the shaped relief (the bottom of the relief is the seabed, the water drowns it):
  shape 0 = strip (the coast of a strait: the model sails a winding channel, `meander` = how winding),
  shape 1 = ring (an atoll round the model), shape 2 = "C" (a bay open on one side).
Sandy beach (bottom of the relief), grass on the benches, rock higher up; `ridge`, `roughness`, `terracing`, `height` = how rocky the relief is.
Palms, trees, bushes and rocks in groups with an `id` (density and ring adjustable). Cloudy sky: a Weather slider (blue sky -> grey -> storm)
drives coverage, haze, sun, ambient light and exposure; the sky keeps the colour of a middling day (a colour cannot be animated).
Budget: full = 0 solids, 4 scatter (40 palms + 30 trees + 140 bushes + 70 rocks), 2 lights; light = 0 / 4 (16 + 12 + 56 + 28) / 2; min = 0 / 0 / 1.
Writes scene.json, scene.light.json, scene.min.json.
"""
import json, os, sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from stagelib import *

THEME = "ocean-tropical"

# Colours (scatter and water show 2 to 3 times brighter: hence very dark).
SEA = "#0b3d4f"                                   # water
SAND, GRASS = "#d9c79a", "#4f7a2c"                # beach (bottom of the relief), grass on the benches
ROCK = ["#6d675c", "#4e4a43", "#7a6f5e", "#3f3d38", "#5f5a50"]   # rock, from bottom to top
ZENITH, HORIZON = "#4a82c8", "#b9cfdc"
PALM_COLORS = ["#0e3008", "#123c0b", "#174610", "#0a2506"]
TREE_COLORS = ["#06150a", "#0b2a0e", "#12380f", "#1d4a12"]
BUSH_COLORS = ["#081d08", "#0f2e0b", "#1a4510", "#2a5e18"]
STONE_COLORS = ["#26231c", "#3a352c", "#4e4739", "#625a48"]

# --- Settings (model radii) --------------------------------------------------------------------------
MAP_RADIUS = 40
SEA_LEVEL = dict(level=0.12, seabed=0.6, hole=0.0, variation=0.9, roughness=0.12,
                 wave_height=0.1, wave_scale=4.0, wave_phase=0.0, calm=4.0, foam=0.8, shore_foam=0.06)   # water level above the seabed = the model's draught (higher = narrower beach); seabed = depth of the bed under the model's base (the beach is at water level); hole = optional dry area under the model (0: the model floats); calm = area round the model without swell
# The island: a low shaped relief. shape 0 strip / 1 ring / 2 "C"; distance = half width of the channel (strip) or radius of the lagoon (ring, "C").
ISLAND = dict(distance=10.0, slope=7.0, height=1.9, roughness=0.35, steps=6, meander=3.0,
              shape=1, opening=110, opening_dir=0, crest=3.0, warp=1.4, ridge=0.25, terracing=0.2)
# Vegetation: ring [inner, outer] on the island, count per group.
VEG = dict(inner=3.0, outer=28.0, palms=40, trees=30, bushes=140, rocks=70)
FOG = dict(start=0.45, end=0.92, density=1.0, color="#a9c3d3", relative=True)
SUN_AZ, SUN_EL = 25, 48
WEATHER = float(os.environ.get("WEATHER", "0.0"))      # 0 blue sky, 0.5 grey, 1 storm (starting value)

def params():
    I, V, F, S = ISLAND, VEG, FOG, SEA_LEVEL
    veg = lambda path: [f"scatter/{g}/{path}" for g in ("palms", "trees", "bushes", "rocks")]
    w = lambda path, a, b: (path, b - a, a)     # value at weather 0 -> a, at weather 1 -> b
    return [
        *common_params(sun=(SUN_AZ, SUN_EL)),
        # Island: shape, size, winding, relief.
        relief_switch(),
        param("relief_height", "Land height (0 = open sea)", 0, 8, I["height"], ["ground/style/depth"], group="Relief", unit="r"),
        param("relief_shape", "Land shape", 0, 2, I["shape"], ["ground/style/shape"], group="Relief", options=["Strait", "Atoll", "Bay"]),
        param("relief_distance", "Channel / lagoon: size", 1, 24, I["distance"], ["ground/style/floor_width"], group="Relief", unit="r"),
        param("relief_slope", "Land width (slope)", 2, 18, I["slope"], ["ground/style/slope_width"], group="Relief", unit="r"),
        param("relief_meander", "Meander", 0, 8, I["meander"], ["ground/style/meander"], group="Relief", unit="r"),
        param("relief_opening", "C opening", 20, 300, I["opening"], ["ground/style/opening"], group="Relief", unit="°", show_when=("relief_shape", [2]), advanced=True),
        param("relief_opening_dir", "C orientation", -180, 180, I["opening_dir"], ["ground/style/opening_dir"], group="Relief", unit="°", show_when=("relief_shape", [2]), advanced=True),
        param("relief_crest", "Ridge width", 0, 10, I["crest"], ["ground/style/crest"], group="Relief", unit="r", show_when=("relief_shape", [1, 2]), advanced=True),
        param("relief_warp", "Warp (less regular coasts)", 0, 6, I["warp"], ["ground/style/warp"], group="Relief", unit="r", advanced=True),
        param("relief_roughness", "Rocky ground: unevenness", 0, 4, I["roughness"], ["ground/style/roughness"], group="Relief", advanced=True),
        param("relief_ridge", "Rocky ground: sharp ridges", 0, 1, I["ridge"], ["ground/style/ridge"], group="Relief", advanced=True),
        param("relief_terracing", "Rocky ground: terraces", 0, 1, I["terracing"], ["ground/style/terracing"], group="Relief", advanced=True),
        param("water_level", "Draught (water level against the base of the model)", -0.3, 1.0, S["level"], ["ground/water/level"], group="Water", unit="r"),
        param("water_seabed", "Sea bed (depth below the base of the model)", 0.1, 3.0, S["seabed"], ["ground/water/seabed"], group="Water", unit="r"),
        # Vegetation of the island.
        param("veg_palms", "Palm trees: density", 0, 120, V["palms"], ["scatter/palms/count"], group="Vegetation"),
        param("veg_trees", "Trees: density", 0, 120, V["trees"], ["scatter/trees/count"], group="Vegetation"),
        param("veg_bushes", "Bushes: density", 0, 400, V["bushes"], ["scatter/bushes/count"], group="Vegetation"),
        param("veg_rocks", "Rocks: density", 0, 250, V["rocks"], ["scatter/rocks/count"], group="Vegetation"),
        param("veg_inner", "Vegetation: inner radius (it only grows on land)", 1, 30, V["inner"], veg("min_radius"), group="Vegetation", unit="r", advanced=True),
        param("veg_outer", "Vegetation: outer radius", 4, 45, V["outer"], veg("max_radius"), group="Vegetation", unit="r", advanced=True),
        # Sea.
        param("water_variation", "Sea: blue / black shades", 0, 1.5, S["variation"], ["ground/water/variation"], group="Water"),
        param("water_wave_height", "Swell: height", 0, 0.6, S["wave_height"], ["ground/water/wave_height"], group="Water", unit="r"),
        param("water_wave_scale", "Swell: wave size", 0.8, 14, S["wave_scale"], ["ground/water/wave_scale"], group="Water", unit="r", advanced=True),
        param("water_wave_phase", "Swell: travel (animate it to move the sea)", 0, 60, S["wave_phase"], ["ground/water/wave_phase"], group="Water", unit="r", advanced=True),
        param("water_hole", "Dry zone under the model (0 = the model floats)", 0, 6, S["hole"], ["ground/water/hole"], group="Water", unit="r", advanced=True),
        param("water_calm", "Calm zone (no swell) around the model", 0, 12, S["calm"], ["ground/water/calm"], group="Water", unit="r"),
        param("water_foam", "Foam on the crests", 0, 1, S["foam"], ["ground/water/foam"], group="Water"),
        param("water_shore_foam", "Foam on the shore: depth", 0, 0.4, S["shore_foam"], ["ground/water/shore_foam"], group="Water", unit="r"),
        param("water_roughness", "Sea: gloss (0 = mirror)", 0, 1, S["roughness"], ["ground/water/roughness"], group="Water", advanced=True),
    ]

def terrain(level, full):
    I, S = ISLAND, SEA_LEVEL
    return ground(
        tex("#cfd8c0", "dirt", tile_size=1100, bump=0.3, roughness=0.97, anti_tiling=True),
        size=MAP_RADIUS, flat_radius=1.6, horizon=True, seed=11, ao=0.8 if full else 0.4, self_shadow=0.7 if full else 0.3, fog=fog(**FOG),
        style=canyon(ROCK, SAND, GRASS, depth=I["height"], floor_width=I["distance"], slope_width=I["slope"], meander=I["meander"], steps=I["steps"] if full else 4, bench=0.5,
                     strata_height=0.5, gain=1.2, roughness=I["roughness"], **layout_style(I)),
        water={**water(level=S["level"], color=SEA, roughness=S["roughness"], hole=S["hole"], variation=S["variation"]), **{k: S[k] for k in ("wave_height", "wave_scale", "wave_phase", "calm", "foam", "shore_foam", "seabed")}})

def build(level):
    sun_light = sun(SUN_AZ, SUN_EL, color="#fff3dc", intensity=3.0 - 2.3 * WEATHER)
    sky = sky_clouds(zenith=ZENITH, horizon=HORIZON, sun_azimuth=SUN_AZ, sun_elevation=SUN_EL, coverage=0.25 + 0.75 * WEATHER, cloud_scale=0.8 + 0.6 * WEATHER,
                     sun_color="#fff6e4", ground="#5a7a8a", haze=0.12 + 0.43 * WEATHER, sun_glow=1.0 - WEATHER)
    if level == "min":
        return scene(lighting=[sun_light], sky=sky_gradient(ZENITH, HORIZON, "#a9c3d3"),
                     ground=ground(tex(SEA, roughness=0.1), size=20, flat_radius=2.0, horizon=True, seed=11), exposure=1.0, environment_intensity=0.7)
    full = level == "full"
    k = 1.0 if full else 0.4
    V = VEG
    ring = dict(min_radius=V["inner"], max_radius=V["outer"])
    return scene(
        lighting=[hemisphere("#bcd6f0", "#6a8a9a", intensity=0.55 - 0.25 * WEATHER), sun_light],
        sky=sky, ground=terrain(level, full),
        scatter=[scatter("palm", int(V["palms"] * k), PALM_COLORS, size=1.1, size_var=0.35, seed=3, min_gap=0.9, id="palms", **ring),
                 scatter("tree", int(V["trees"] * k), TREE_COLORS, size=1.2, size_var=0.4, width=0.85, seed=5, min_gap=1.1, id="trees", **ring),
                 scatter("bush", int(V["bushes"] * k), BUSH_COLORS, size=0.5, size_var=0.5, width=1.6, seed=7, min_gap=0.5, id="bushes", **ring),
                 scatter("boulder", int(V["rocks"] * k), STONE_COLORS, size=0.5, size_var=0.8, seed=9, min_gap=0.6, id="rocks", **ring)],
        exposure=1.0 - 0.15 * WEATHER, environment_intensity=0.75, params=params())

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    for level, name in (("full", "scene.json"), ("light", "scene.light.json"), ("min", "scene.min.json")):
        (here / name).write_text(json.dumps(build(level), indent=1) + "\n")
        print(THEME, level, "->", name)
