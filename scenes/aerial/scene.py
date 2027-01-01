#!/usr/bin/env python3
"""High in the sky | family: OPEN, REALISTIC.
No ground and no solid: the sky all round (engine's aerial sky), far cloud banks round and below the model, thin high
clouds, and one to three suns. Meant for anything that flies.
Writes scene.json, scene.light.json, scene.min.json.
"""
import sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from stagelib import *
from skylib import *
import json

THEME = "aerial"
SUN = (38, 34)                 # azimuth, elevation
SUN2, SUN3 = (-65, 16), (150, 40)
SUN_I, SUN2_I, SUN3_I = 2.8, 0.9, 0.6
# kind, size, direction, height, fade, variation: what each neighbour planet starts from (as the engine's defaults)
PLANETS = ((0, 18, -150, 22, 0.25, 1), (1, 8, -112, 40, 0.2, 4), (2, 4, 172, 44, 0.15, 7))
ZENITH, HORIZON, BELOW = "#2b66b8", "#b9d6ee", "#3d6190"

def build(level):
    sky = sky_clouds(ZENITH, HORIZON, SUN[0], SUN[1], coverage=0.62, cloud_scale=1.0, sun_color="#fff3dd", ground=BELOW, haze=0.4)
    sky["clouds"]["aerial"] = dict(cloud_height=-12.0, cloud_depth=22.0, cirrus=0.45, drift=0.0, suns=1.0,
                                   sun2=extra_sun(*SUN2, 0.8, "#ffb070"), sun3=extra_sun(*SUN3, 0.5, "#9fc4ff"))
    lights = [hemisphere("#cfe2fa", "#6f87a8", intensity=0.85),
              sun(SUN[0], SUN[1], color="#fff0d8", intensity=SUN_I),
              sun(*SUN2, color="#ffb070", intensity=SUN2_I, shadow=False, id="sun2"),
              sun(*SUN3, color="#9fc4ff", intensity=SUN3_I, shadow=False, id="sun3")]
    lights[2]["enabled"] = lights[3]["enabled"] = False

    A = "sky/clouds/aerial"
    params = sun_params(SUN, SUN2, SUN3)
    params += [
        param("cloud_height", "Cloud height", -45, 25, -12, ["sky/aerial/cloud_height"], group="Far clouds", unit="°", tab="sky"),
        param("cloud_depth", "Cloud spread", 6, 45, 22, ["sky/aerial/cloud_depth"], group="Far clouds", unit="°", tab="sky"),
        param("cloud_cirrus", "High clouds", 0, 1, 0.45, ["sky/aerial/cirrus"], group="Far clouds", tab="sky"),
        param("cloud_drift", "Cloud drift", -180, 180, 0, ["sky/aerial/drift"], group="Far clouds", unit="°", tab="sky"),
    ]
    params += planet_params(PLANETS)
    return scene(lights, sky, ground=None, exposure=1.0, environment_intensity=0.65, params=params)

for level, name in (("full", "scene"), ("light", "scene.light"), ("min", "scene.min")):
    (ROOT / THEME / f"{name}.json").write_text(json.dumps(build(level), separators=(",", ":")))
print("aerial -> scene.json")
