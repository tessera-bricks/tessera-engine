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
(here.parent / "sky_bodies.json").write_text(json.dumps(out, separators=(",", ":")))
print("sky_bodies.json", len(out["params"]), "settings,", len(out["lights"]), "lights")
