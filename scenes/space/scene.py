#!/usr/bin/env python3
"""Deep space | family: OPEN, REALISTIC.
No ground and no solid: stars all round (engine's aerial sky, out of the atmosphere), a nebula, a galaxy, a pulsar and a
black hole, one to three suns and up to three neighbour planets. Meant for ships and probes.
Writes scene.json, scene.light.json, scene.min.json.
"""
import sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from stagelib import *
from skylib import *
import json

THEME = "space"
SUN = (48, 30)                 # azimuth, elevation
SUN2, SUN3 = (-70, 8), (138, 46)
SUN_I, SUN2_I, SUN3_I = 2.9, 0.9, 0.6
# kind, size, direction, height, fade, variation: what each neighbour planet starts from
PLANETS = ((0, 16, -150, 14, 0.0, 1), (1, 7, -108, 36, 0.0, 4), (2, 3.5, 176, 40, 0.0, 7))
NEBULA = ("#3a2a8c", "#c0407a", "#40c0d0")

def deep(azimuth, elevation, size, tilt, roll, color_a, color_b, detail=2.0, twist=1.0, shown=0.0):
    return dict(shown=shown, azimuth=azimuth, elevation=elevation, size=size, tilt=tilt, roll=roll, turn=0.0, axis=0.0, guide=0.0, glow=1.0,
                detail=detail, twist=twist, color_a=c(color_a), color_b=c(color_b))

GALAXY = deep(-40, 34, 14, 35, 25, "#ffe8c0", "#7aa8ff")
PULSAR = deep(62, 34, 7, 35, 20, "#bfe4ff", "#5a8cff", detail=1.0)
HOLE = deep(150, 18, 6, 12, -12, "#ffd9a0", "#ff6a1a", detail=1.0)
SPACE = dict(stars=0.55, star_brightness=1.0, star_colors=0.6, band=0.5, nebula=0.8, nebula_cover=0.6, nebula_scale=1.0, nebula_seed=3.0,
             nebula_color_a=c(NEBULA[0]), nebula_color_b=c(NEBULA[1]), nebula_color_c=c(NEBULA[2]), galaxy=GALAXY, pulsar=PULSAR, black_hole=HOLE)

def space_params():
    S = "sky/aerial/space"

    def of(id, label, lo, hi, default, path, group, **kw):
        return param(id, label, lo, hi, default, [f"{S}/{path}"], group=group, tab="sky", **kw)

    out = [
        of("stars", "Star count", 0, 1, SPACE["stars"], "stars", "Stars"),
        of("star_brightness", "Star brightness", 0, 3, 1, "star_brightness", "Stars"),
        of("star_colors", "Star colours", 0, 1, SPACE["star_colors"], "star_colors", "Stars"),
        of("star_band", "Milky band", 0, 1, SPACE["band"], "band", "Stars"),
        of("nebula", "Nebula strength", 0, 1, SPACE["nebula"], "nebula", "Nebula"),
        of("nebula_cover", "Nebula spread", 0, 1, SPACE["nebula_cover"], "nebula_cover", "Nebula"),
        of("nebula_scale", "Nebula detail", 0.3, 3, 1, "nebula_scale", "Nebula"),
        of("nebula_seed", "Variation", 0, 20, SPACE["nebula_seed"], "nebula_seed", "Nebula"),
    ]
    out += [param_color(f"nebula_color_{k}", label, color, [f"{S}/nebula_color_{k}"], group="Nebula", tab="sky")
            for k, label, color in zip("abc", ("First colour", "Second colour", "Third colour"), NEBULA)]
    for key, group, start, sizes in (("galaxy", "Galaxy", GALAXY, (2, 45)), ("pulsar", "Pulsar", PULSAR, (1, 25)), ("black_hole", "Black hole", HOLE, (1, 25))):
        show = (f"{key}_on", [1])

        def obj(name, label, lo, hi, path, **kw):
            return of(f"{key}_{name}", label, lo, hi, start[path], f"{key}/{path}", group, show_when=show, **kw)

        out += [
            of(f"{key}_on", group, 0, 1, 0, f"{key}/shown", group, options=["Hidden", "Shown"]),
            obj("az", "Direction", -180, 180, "azimuth", unit="°"),
            obj("el", "Height", -60, 80, "elevation", unit="°"),
            obj("size", "Apparent size", sizes[0], sizes[1], "size", unit="°"),
            obj("tilt", "Beam angle" if key == "pulsar" else "Disc tilt", 0, 90, "tilt", unit="°"),
            obj("roll", "Axis lean" if key == "pulsar" else "Lean", -180, 180, "roll", unit="°"),
            obj("turn", "Rotation", -180, 180, "turn", unit="°"),
            obj("glow", "Brightness", 0, 2, "glow"),
        ]
        if key == "galaxy":
            out += [obj("arms", "Arms", 1, 6, "detail"), obj("twist", "Arm winding", 0, 2.5, "twist")]
        if key == "pulsar":
            out += [obj("axis", "Axis towards you", -90, 90, "axis", unit="°"),
                    obj("guide", "Show the axis", 0, 1, "guide", options=["Hidden", "Shown"]),
                    obj("beam", "Beam length", 0.2, 2.5, "detail")]
        if key == "black_hole":
            out += [obj("lensing", "Light bending", 0, 2, "detail")]
        out += [param_color(f"{key}_color_{k}", label, f"#{start['color_' + k]:06x}", [f"{S}/{key}/color_{k}"], group=group, tab="sky", show_when=show)
                for k, label in (("a", "First colour"), ("b", "Second colour"))]
    return out

def build(level):
    sky = sky_clouds("#02030a", "#05070f", SUN[0], SUN[1], coverage=0.0, cloud_scale=1.0, sun_color="#fff3dd", ground="#02030a", haze=0.0)
    sky["clouds"]["aerial"] = dict(cloud_height=-12.0, cloud_depth=22.0, cirrus=0.0, drift=0.0, suns=1.0, backdrop=1.0,
                                   sun2=extra_sun(*SUN2, 0.8, "#ffb070"), sun3=extra_sun(*SUN3, 0.5, "#9fc4ff"), space=SPACE)
    # in the void the shadows are deep: little light from all round
    lights = [hemisphere("#56648c", "#241c34", intensity=0.55),
              sun(SUN[0], SUN[1], color="#fff4e2", intensity=SUN_I),
              sun(*SUN2, color="#ffb070", intensity=SUN2_I, shadow=False, id="sun2"),
              sun(*SUN3, color="#9fc4ff", intensity=SUN3_I, shadow=False, id="sun3")]
    lights[2]["enabled"] = lights[3]["enabled"] = False
    params = sun_params(SUN, SUN2, SUN3, low=-85) + space_params() + planet_params(PLANETS)
    return scene(lights, sky, ground=None, exposure=1.0, environment_intensity=0.5, params=params)

if __name__ == "__main__":
    for level, name in (("full", "scene"), ("light", "scene.light"), ("min", "scene.min")):
        (ROOT / THEME / f"{name}.json").write_text(json.dumps(build(level), separators=(",", ":")))
    print("space -> scene.json")
