#!/usr/bin/env python3
"""Arctic ocean | family: OPEN, REALISTIC.
Cold open sea: the same water as the tropical ocean (swell and foam from noise, calm area round the model, adjustable draught and bed).
The TERRAIN is PACK ICE / a glacier: the same shaped relief (strip = strait, ring = pack ice all round, "C" = bay; winding, terraces, crests),
but in ice and snow: white to blue strata (more or less deep), snow on the benches, an edge of ice at water level.
No vegetation: ice blocks on the pack ice and ICEBERGS (floating white boulders, where the sea is deep).
Sky with low pale clouds, low sun; Weather slider (clear -> grey -> storm).
Budget: full = 0 solids, 2 scatter (70 blocks + 10 icebergs), 2 lights; light = 0 / 2 (28 + 4) / 2; min = 0 / 0 / 1.
Writes scene.json, scene.light.json, scene.min.json.
"""
import json, os, sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from stagelib import *

THEME = "ocean-arctic"

# Colours (scatter and water show 2 to 3 times brighter: hence very dark).
SEA = "#093a54"                                   # cold water, very dark (shows brighter)
ICE_EDGE, SNOW = "#9cc4de", "#e4f0f8"               # pale ice at water level (bottom of the relief), snow on the benches
ROCK = ["#cfe0ec", "#a9c9e0", "#8db8d8", "#dbe9f3", "#9cc2dd", "#6ea3cc"]   # strata: white, more or less deep ice blue
ZENITH, HORIZON = "#6d9bc6", "#d3dfe8"
ICE_COLORS = ["#8fa6b6", "#a9bdca", "#7d95a6", "#b8c9d4"]   # icebergs: light blue-grey (shows brighter) + white snow on top
BLOCK_COLORS = ["#9fb7c8", "#b9cddb", "#8aa6ba", "#c8d8e4"]   # ice blocks on the pack ice

# --- Settings (model radii) --------------------------------------------------------------------------
MAP_RADIUS = 40
SEA_LEVEL = dict(level=0.12, seabed=0.6, hole=0.0, variation=0.9, roughness=0.12,
                 wave_height=0.1, wave_scale=4.0, wave_phase=0.0, calm=4.0, foam=0.8, shore_foam=0.06)   # water level above the seabed = the model's draught (higher = narrower beach); seabed = depth of the bed under the model's base (the beach is at water level); hole = optional dry area under the model (0: the model floats); calm = area round the model without swell
# The island: a low shaped relief. shape 0 strip / 1 ring / 2 "C"; distance = half width of the channel (strip) or radius of the lagoon (ring, "C").
ISLAND = dict(distance=10.0, slope=7.0, height=0.9, roughness=0.5, steps=6, meander=3.0,
              shape=1, opening=110, opening_dir=0, crest=3.0, warp=1.8, ridge=0.35, terracing=0.5)
# Ice blocks on the pack ice (ring) and floating icebergs (white boulders, where the sea is deep).
BLOCKS = dict(count=70, size=0.5, size_var=0.8, inner=3.0, outer=28.0)
ICE = dict(count=10, size=1.3, size_var=0.7, inner=7.0, outer=34.0, snow=0.9)
FOG = dict(start=0.45, end=0.92, density=1.0, color="#c4d4e0", relative=True)
SUN_AZ, SUN_EL = 25, 24
WEATHER = float(os.environ.get("WEATHER", "0.3"))      # 0 blue sky, 0.5 grey, 1 storm (starting value)

def params():
    I, V, F, S, B = ISLAND, BLOCKS, FOG, SEA_LEVEL, ICE
    w = lambda path, a, b: (path, b - a, a)     # value at weather 0 -> a, at weather 1 -> b
    return [
        *common_params(sun=(SUN_AZ, SUN_EL)),
        # Island: shape, size, winding, relief.
        relief_switch(),
        param("relief_height", "Ice height (0 = open sea)", 0, 8, I["height"], ["ground/style/depth"], group="Relief", unit="r"),
        param("relief_shape", "Pack ice shape", 0, 2, I["shape"], ["ground/style/shape"], group="Relief", options=["Strait", "Atoll", "Bay"]),
        param("relief_distance", "Channel / lagoon: size", 1, 24, I["distance"], ["ground/style/floor_width"], group="Relief", unit="r"),
        param("relief_slope", "Pack ice width (slope)", 2, 18, I["slope"], ["ground/style/slope_width"], group="Relief", unit="r"),
        param("relief_meander", "Meander", 0, 8, I["meander"], ["ground/style/meander"], group="Relief", unit="r"),
        param("relief_opening", "C opening", 20, 300, I["opening"], ["ground/style/opening"], group="Relief", unit="°", show_when=("relief_shape", [2]), advanced=True),
        param("relief_opening_dir", "C orientation", -180, 180, I["opening_dir"], ["ground/style/opening_dir"], group="Relief", unit="°", show_when=("relief_shape", [2]), advanced=True),
        param("relief_crest", "Ridge width", 0, 10, I["crest"], ["ground/style/crest"], group="Relief", unit="r", show_when=("relief_shape", [1, 2]), advanced=True),
        param("relief_warp", "Warp (less regular coasts)", 0, 6, I["warp"], ["ground/style/warp"], group="Relief", unit="r", advanced=True),
        param("relief_roughness", "Ice: unevenness", 0, 4, I["roughness"], ["ground/style/roughness"], group="Relief", advanced=True),
        param("relief_ridge", "Ice: sharp ridges", 0, 1, I["ridge"], ["ground/style/ridge"], group="Relief", advanced=True),
        param("relief_terracing", "Ice: terraces (cliffs)", 0, 1, I["terracing"], ["ground/style/terracing"], group="Relief", advanced=True),
        param("water_level", "Draught (water level against the base of the model)", -0.3, 1.0, S["level"], ["ground/water/level"], group="Water", unit="r"),
        param("water_seabed", "Sea bed (depth below the base of the model)", 0.1, 3.0, S["seabed"], ["ground/water/seabed"], group="Water", unit="r"),
        # Ice blocks on the pack ice.
        param("blocks_count", "Ice blocks: density", 0, 250, V["count"], ["scatter/blocks/count"], group="Blocks and icebergs"),
        param("blocks_size", "Ice blocks: size", 0.1, 3, V["size"], ["scatter/blocks/size"], group="Blocks and icebergs", unit="r"),
        param("blocks_inner", "Ice blocks: inner radius", 1, 30, V["inner"], ["scatter/blocks/min_radius"], group="Blocks and icebergs", unit="r", advanced=True),
        param("blocks_outer", "Ice blocks: outer radius", 4, 45, V["outer"], ["scatter/blocks/max_radius"], group="Blocks and icebergs", unit="r", advanced=True),
        # Icebergs.
        param("bergs_count", "Icebergs: count", 0, 60, B["count"], ["scatter/icebergs/count"], group="Blocks and icebergs"),
        param("bergs_size", "Icebergs: size", 0.3, 6, B["size"], ["scatter/icebergs/size"], group="Blocks and icebergs", unit="r"),
        param("bergs_var", "Icebergs: size variation", 0, 1, B["size_var"], ["scatter/icebergs/size_var"], group="Blocks and icebergs", advanced=True),
        param("bergs_inner", "Icebergs: inner radius", 2, 40, B["inner"], ["scatter/icebergs/min_radius"], group="Blocks and icebergs", unit="r", advanced=True),
        param("bergs_outer", "Icebergs: outer radius", 6, 60, B["outer"], ["scatter/icebergs/max_radius"], group="Blocks and icebergs", unit="r", advanced=True),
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
        tex("#ffffff", tile_size=1100, bump=0.1, roughness=0.55),
        size=MAP_RADIUS, flat_radius=1.6, horizon=True, seed=11, ao=0.8 if full else 0.4, self_shadow=0.7 if full else 0.3, fog=fog(**FOG),
        style=canyon(ROCK, ICE_EDGE, SNOW, depth=I["height"], floor_width=I["distance"], slope_width=I["slope"], meander=I["meander"], steps=I["steps"] if full else 4, bench=0.5,
                     strata_height=0.3, gain=0.85, roughness=I["roughness"], **layout_style(I)),
        water={**water(level=S["level"], color=SEA, roughness=S["roughness"], hole=S["hole"], variation=S["variation"]), **{k: S[k] for k in ("wave_height", "wave_scale", "wave_phase", "calm", "foam", "shore_foam", "seabed")}})

def build(level):
    sun_light = sun(SUN_AZ, SUN_EL, color="#fff0e0", intensity=3.0 - 2.3 * WEATHER)
    sky = sky_clouds(zenith=ZENITH, horizon=HORIZON, sun_azimuth=SUN_AZ, sun_elevation=SUN_EL, coverage=0.25 + 0.75 * WEATHER, cloud_scale=0.8 + 0.6 * WEATHER,
                     sun_color="#fff2e0", ground="#a9bccb", haze=0.12 + 0.43 * WEATHER, sun_glow=1.0 - WEATHER)
    if level == "min":
        return scene(lighting=[sun_light], sky=sky_gradient(ZENITH, HORIZON, "#c4d4e0"),
                     ground=ground(tex(SEA, roughness=0.1), size=20, flat_radius=2.0, horizon=True, seed=11), exposure=1.0, environment_intensity=0.7)
    full = level == "full"
    k = 1.0 if full else 0.4
    V = BLOCKS
    ring = dict(min_radius=V["inner"], max_radius=V["outer"])
    return scene(
        lighting=[hemisphere("#c4daf0", "#9fb8cc", intensity=0.6 - 0.3 * WEATHER), sun_light],
        sky=sky, ground=terrain(level, full),
        scatter=[scatter("boulder", int(V["count"] * k), BLOCK_COLORS, size=V["size"], size_var=V["size_var"], snow=0.8, snow_color="#ffffff", seed=9, min_gap=0.6, id="blocks", **ring),
                 scatter("boulder", int(ICE["count"] * k), ICE_COLORS, size=ICE["size"], size_var=ICE["size_var"], snow=ICE["snow"], snow_color="#ffffff", seed=13, min_gap=3.0,
                         id="icebergs", on_water=True, min_radius=ICE["inner"], max_radius=ICE["outer"])],
        exposure=1.0 - 0.15 * WEATHER, environment_intensity=0.75, params=params())

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    for level, name in (("full", "scene.json"), ("light", "scene.light.json"), ("min", "scene.min.json")):
        (here / name).write_text(json.dumps(build(level), indent=1) + "\n")
        print(THEME, level, "->", name)
