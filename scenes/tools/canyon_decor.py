"""The decor shared by the open `canyon` scenes (desert, desert-arctic, desert-toundra, vallee-montagneuse, marecage, jungle).

A theme is a dict of colours and starting values; this module builds the scene from it. Every theme offers the same elements on the
ground (rocks, map gravel, trail gravel, conifers, broadleaf trees, palms, bushes): the ones it does not use are there with a count of 0,
so that the panel ("Elements poses") can add them. The same settings (relief_*, cascade_*, trail_*, water_*) have the same ids everywhere.

Theme keys:
  sun (azimuth, elevation), sun_light dict, hemisphere dict, sky dict (sky_clouds args), haze (horizon of the "min" sky)
  map_radius, mountains (see mountain_params), canyon dict (strata, floor, dust, bench, strata_height, gain), fog dict
  texture dict (tex args), ground dict (extra ground() args), seed, water dict or None
  stones dict (the ground's small stones: full, light, size, color, max_radius), light_steps, ao (full, light), shadow (full, light)
  mountains["enabled"] = False: a plain ground (relief, dunes) until the relief is switched on; falls "enabled" = False: hidden
  trail dict (trail() args, with color; enabled=False hides it), trail_gravel (density), falls (waterfall() args), cascade_label
  groups: the scatter groups the theme uses, made with `group()`; palettes: colours of the groups it does not use
  min dict (color, roughness), environment (full, min)
"""
import json
from pathlib import Path
from stagelib import *

def group(id, kind, full, light, colors, size, **kw):
    """A scatter group of a theme: `full` and `light` = its count at each level; the rest goes to stagelib.scatter()."""
    return dict(id=id, full=full, light=light, kind=kind, colors=colors, size=size, kw=kw)

def _trail_gravel(count, colors):
    return group("trail_gravel", "pebble", count, int(count * 0.4), colors, 0.05, size_var=0.9, seed=23, min_gap=0.05, on_trail=True, keep_off_trail=False)

def _unused(id, palettes):
    """The group `id` with nothing in it, for a theme that does not use it."""
    shape = {
        "rocks": ("boulder", 0.6, dict(size_var=0.8, seed=4, min_gap=0.8, min_radius=5.0, max_radius=22)),
        "gravel": ("pebble", 0.08, dict(size_var=0.9, seed=29, min_gap=0.06, min_radius=2.8, max_radius=16.0)),
        "conifers": ("conifer", 1.5, dict(size_var=0.55, seed=9, min_gap=1.3, min_radius=5.5, max_radius=17)),
        "trees": ("tree", 1.5, dict(size_var=0.45, width=0.85, seed=13, min_gap=1.5, min_radius=5.0, max_radius=19)),
        "palms": ("palm", 1.9, dict(size_var=0.4, width=0.36, seed=11, min_gap=1.4, min_radius=5.0, max_radius=19)),
        "bushes": ("bush", 0.5, dict(size_var=0.55, width=1.6, seed=17, min_gap=0.45, min_radius=4.0, max_radius=19)),
    }
    kind, size, kw = shape[id]
    return group(id, kind, 0, 0, palettes[id], size, **kw)

def groups_of(T):
    """The theme's groups, then the standard ones it lacks (empty). Appended last, so they do not move the others."""
    out = list(T["groups"])
    have = {g["id"] for g in out}
    if "trail_gravel" not in have:
        out.append(_trail_gravel(T["trail_gravel"], T["palettes"]["gravel"]))
    wanted = (() if have & {"rocks", "drifts"} else ("rocks",)) + ("gravel", "conifers", "trees", "palms", "bushes")
    return out + [_unused(i, T["palettes"]) for i in wanted if i not in have]

def params(T):
    M, W, F, label = T["mountains"], T.get("water"), T["falls"], T.get("cascade_label", "Waterfall")
    water_rows = [] if W is None else [
        param("water_level", "Water: level", 0, 0.15, W["level"], ["ground/water/level"], group="Water"),
        param("water_variation", "Water: blue / black variations", 0, 1.5, W["variation"], ["ground/water/variation"], group="Water"),
        param("water_hole", "Water: dry zone around the model", 0, 8, W["hole"], ["ground/water/hole"], group="Water", unit="r", advanced=True),
    ]
    return [
        *common_params(sun=T["sun"]),
        *mountain_params(M),
        *water_rows,
        param("cascade_on", label, 0, 1, 1 if F[0].get("enabled", True) else 0, ["waterfalls/cascade/enabled"], group="Waterfall", options=["Hidden", "Shown"], show_when=("relief_on", [1])),
        *waterfall_params(F[0], "Waterfall", "cascade", show_when=("cascade_on", [1])),
        param("cascade2_on", "Second waterfall", 0, 1, 1 if F[1].get("enabled", True) else 0, ["waterfalls/cascade2/enabled"], group="Waterfall 2", options=["Hidden", "Shown"], show_when=("relief_on", [1])),
        *waterfall_params(F[1], "Waterfall 2", "cascade2", show_when=("cascade2_on", [1])),
        *trail_params(T["trail"], T["trail_gravel"]),
    ]

def terrain(T, full):
    M, C, S = T["mountains"], T["canyon"], T["stones"]
    i = 0 if full else 1
    water_kw = {} if T.get("water") is None else {"water": water(**T["water"])}
    return ground(
        tex(**T["texture"]),
        size=T["map_radius"], flat_radius=2.6, horizon=True, seed=T["seed"], ao=T["ao"][i], self_shadow=T["shadow"][i], fog=fog(**T["fog"]),
        trail=trail(**T["trail"], seed=5), **water_kw, **T.get("ground", {}),
        style=canyon(C["strata"], C["floor"], C["dust"], **({} if M.get("enabled", True) else {"enabled": False}), depth=M["height"], floor_width=M["distance"], slope_width=M["slope"], meander=M["meander"],
                     steps=M["steps"] if full else T["light_steps"], bench=C["bench"], **layout_style(M), roughness=M["roughness"],
                     strata_height=C["strata_height"], gain=C["gain"]),
        rocks=rocks(S["full"] if full else S["light"], S["size"], S["color"], min_radius=S.get("min_radius", 2.8), max_radius=S["max_radius"]))

def build(T, level):
    sun_light = sun(*T["sun"], **T["sun_light"])
    sky = T["sky"]
    if level == "min":
        return scene(lighting=[sun_light], sky=sky_gradient(sky["zenith"], sky["horizon"], T["haze"]),
                     ground=ground(tex(T["min"]["color"], roughness=T["min"]["roughness"]), size=T["min"]["size"], flat_radius=2.6, horizon=True, seed=T["seed"]),
                     exposure=1.0, environment_intensity=T["environment"][1])
    full = level == "full"
    return scene(
        lighting=[hemisphere(**T["hemisphere"]), sun_light],
        sky=sky_clouds(sun_azimuth=T["sun"][0], sun_elevation=T["sun"][1], **sky),
        ground=terrain(T, full),
        scatter=[scatter(g["kind"], g["full"] if full else g["light"], g["colors"], size=g["size"], id=g["id"], **g["kw"]) for g in groups_of(T)],
        exposure=1.0, environment_intensity=T["environment"][0], params=params(T),
        waterfalls=[waterfall(**f) for f in T["falls"]] if full else [waterfall(**T["falls"][0])])

def run(name, T, file):
    """Writes scene.json, scene.light.json and scene.min.json next to the theme's scene.py."""
    here = Path(file).resolve().parent
    for level, out in (("full", "scene.json"), ("light", "scene.light.json"), ("min", "scene.min.json")):
        (here / out).write_text(json.dumps(build(T, level), indent=1) + "\n")
        print(name, level, "->", out)
