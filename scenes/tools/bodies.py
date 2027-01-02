#!/usr/bin/env python3
"""The bodies any setting with a painted sky can be given (suns, planets, far objects): their starting values, their lights and
their settings, written to ../sky_bodies.json, which the engine adds to a scene (tessera_stage::StageState::add_bodies)."""
import json, runpy, pathlib, sys
here = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(here))
space = runpy.run_path(str(here.parent / "space" / "scene.py"), run_name="bodies")
scene = space["build"]("full")
out = dict(aerial=dict(scene["sky"]["clouds"]["aerial"], grounded=1.0, backdrop=0.0, night=1.0),
           lights=[l for l in scene["lighting"] if l.get("id") in ("sun2", "sun3")],
           # the first sun is the setting's own
           params=[p for p in scene["params"] if p["id"] not in ("sun_az", "sun_el")])
# the moon
from stagelib import c, param, param_color
MOON = dict(shown=0.0, azimuth=-60.0, elevation=30.0, size=3.0, phase=0.75, tilt=0.0, craters=0.6, halo=0.7, light=0.3, color=c("#dce3f0"))
out["aerial"]["moon"] = MOON
def moon(name, label, lo, hi, path, **kw):
    return param(f"moon_{name}", label, lo, hi, MOON[path], [f"sky/aerial/moon/{path}"], group="Moon", tab="sky", show_when=("moon_on", [1]), **kw)
out["params"] += [
    param("moon_on", "Moon", 0, 1, 0, ["sky/aerial/moon/shown"], group="Moon", tab="sky", options=["Hidden", "Shown"]),
    moon("az", "Direction", -180, 180, "azimuth", unit="°"),
    moon("el", "Height", -40, 85, "elevation", unit="°"),
    moon("size", "Apparent size", 0.5, 15, "size", unit="°"),
    param("moon_phase_mode", "Phase", 0, 1, 0, [("sky/aerial/moon/auto_phase", -1, 1)], group="Moon", tab="sky", show_when=("moon_on", [1]),
          options=["From the suns", "By hand"]),
    moon("phase", "Lit share", 0, 1, "phase"),
    moon("tilt", "Lean", -180, 180, "tilt", unit="°"),
    moon("craters", "Craters", 0, 1, "craters"),
    moon("halo", "Halo", 0, 2, "halo"),
    moon("light", "Moonlight", 0, 1, "light"),
    param_color("moon_color", "Colour", "#dce3f0", ["sky/aerial/moon/color"], group="Moon", tab="sky", show_when=("moon_on", [1])),
]
(here.parent / "sky_bodies.json").write_text(json.dumps(out, separators=(",", ":")))
print("sky_bodies.json", len(out["params"]), "settings,", len(out["lights"]), "lights")
