"""Builders for scene JSON (the format of `tessera_stage::StageState`).

Colours are "#rrggbb" strings here and integers in the file. Distances are in model radii; with
`on_ground=True` a solid's height counts from the floor, so a scene fits any model.
"""
import json, math, random
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

def c(h):
    return int(h.lstrip("#"), 16) if isinstance(h, str) else h

def mix(a, b, t):
    """Blend two colours ("#rrggbb"); t=0 gives a."""
    a, b = c(a), c(b)
    ch = lambda s: round(((a >> s) & 255) * (1 - t) + ((b >> s) & 255) * t)
    return "#%02x%02x%02x" % (ch(16), ch(8), ch(0))

def palette(theme):
    p = json.loads((ROOT / theme / "palette.json").read_text())
    return {k: [h for h, _ in p[k]] for k in ("overall", "sky", "ground")} | {"lum": p["mean_luminance"]}

# --- sky -----------------------------------------------------------------------------------------
def sky_clouds(zenith, horizon, sun_azimuth=35, sun_elevation=45, coverage=0.35, cloud_scale=0.85, sun_color="#fff1d6",
               ground="#9a8f7e", haze=0.35, sun_size=1.0, sun_glow=1.0):
    return {"clouds": dict(sun_azimuth=sun_azimuth, sun_elevation=sun_elevation, coverage=coverage, cloud_scale=cloud_scale,
                           zenith=c(zenith), horizon=c(horizon), sun_color=c(sun_color), ground=c(ground), haze=haze,
                           sun_size=sun_size, sun_glow=sun_glow)}

def sky_gradient(top, bottom, horizon):
    return {"gradient": dict(top=c(top), bottom=c(bottom), horizon=c(horizon))}

def sky_color(color):
    return {"color": c(color)}

# --- lights --------------------------------------------------------------------------------------
def _light(id, kind, color, intensity, shadow, space="model"):
    return dict(id=id, kind=kind, color=c(color), intensity=intensity, enabled=True, cast_shadow=shadow, space=space)

def ambient(intensity=0.2, color="#ffffff", id="ambient"):
    return _light(id, "ambient", color, intensity, False)

def hemisphere(sky, ground, intensity=0.5, id="sky"):
    return _light(id, {"hemisphere": {"ground_color": c(ground)}}, sky, intensity, False)

def sun(azimuth, elevation, color="#fff0d8", intensity=2.5, shadow=True, id="sun"):
    return _light(id, {"directional": dict(azimuth=azimuth, elevation=elevation)}, color, intensity, shadow)

def spot(id, position, target, angle=28, penumbra=0.6, color="#ffffff", intensity=4.0, shadow=False):
    return _light(id, {"spot": dict(position=position, target=target, angle=angle, penumbra=penumbra)}, color, intensity, shadow)

def point(id, position, color="#ffffff", intensity=2.0):
    return _light(id, {"point": dict(position=position)}, color, intensity, False)

def area(id, position, target, width=2.0, height=1.0, color="#ffffff", intensity=2.0):
    return _light(id, {"area": dict(position=position, target=target, width=width, height=height)}, color, intensity, False)

# --- surfaces ------------------------------------------------------------------------------------
def material(kind="concrete", wear=0.0, wet=0.0, joints=0.0, cracks=0.0, stains=0.0, diamond=0.0, wave=0.0, angle=0.0, contrast=0.0):
    """"concrete", "asphalt" or "grass" (joints = width of the mowing stripes), computed from the position (tessera_stage::MaterialSpec): its grain follows the model's size.
    wear, wet, cracks, stains are 0-1; joints = side of the slabs in model radii (0 = none)."""
    return dict(kind=kind, wear=wear, wet=wet, joints=joints, cracks=cracks, stains=stains,
                **(dict(diamond=diamond, wave=wave, angle=angle, contrast=contrast) if kind == "checker" else {}))

def tex(color="#ffffff", procedural=None, tile_size=200.0, bump=0.0, roughness=0.8, metalness=0.0, anti_tiling=False, material=None):
    return dict(material=material, procedural=procedural, color=c(color), tile_size=tile_size, bump=bump, roughness=roughness,
                metalness=metalness, anti_tiling=anti_tiling)

def rocks(count, size, color, min_radius=None, max_radius=None):
    return dict(count=count, size=size, color=c(color), min_radius=min_radius, max_radius=max_radius)

def ground(texture, size=40.0, shape="disc", relief=0.0, relief_scale=3.0, edge_fade=0.0, variation=0.0, rocks=None,
           seed=1, flat_radius=None, horizon=False, reflection=0.0, reflection_blur=1.0, style=None, ao=0.0, self_shadow=0.0, fog=None, water=None, trail=None, glow=0.0, paint=(), roll=None):
    return dict(**(dict(roll=roll) if roll else {}), paint=list(paint), style=style, fog=fog, water=water, trail=trail, glow=glow, ao=ao, self_shadow=self_shadow, shape=shape, size=size, relief=relief, relief_scale=relief_scale, edge_fade=edge_fade, variation=variation,
                texture=texture, rocks=rocks, seed=seed, flat_radius=flat_radius, horizon=horizon,
                reflection=reflection, reflection_blur=reflection_blur)

def roll(height, length, seed=0, flat=None, pads=()):
    """Soft hills that move with the spots (tessera_stage::RollSpec); `flat` = [x0, z0, x1, z1] stays level."""
    return dict(height=height, length=length, seed=seed, flat=flat, **(dict(pads=[[round(v, 2) for v in p] for p in pads]) if pads else {}))

def wall(id, side, texture, width=6.0, height=3.0, distance=1.3, cove=0.0):
    return dict(id=id, side=side, width=width, height=height, distance=distance, cove=cove, texture=texture)

def platform(top, side, shape="disc", radius=3.0, height=0.12, reflection=0.9, reflection_blur=0.8):
    return dict(shape=shape, radius=radius, height=height, top=top, reflection=reflection, reflection_blur=reflection_blur, side=side)

def param(id, label, min, max, default, targets, group=None, unit=None, options=(), show_when=None, tab="ground", advanced=False, color=False):
    """A setting the scene offers (tessera_stage::ParamSpec): a slider that writes its targets, animatable as params/<id>.
    targets: paths ("walls/*/height", "ground/style/depth"...) or (path, scale, offset) tuples; target = offset + scale * value.
    show_when: (id of another param, [values]) : shown only while that param is one of these (e.g. ("relief_shape", [2])).
    options: names of a choice (the value is the number of the chosen one; shown as buttons, min/max ignored).
    tab: the tab of the unified "Decor" panel it sits in: "sky", "ground", "structure" or "render". advanced: folded away by default.
    Ids are `<block>_<name>` (relief_*, water_*, veg_*, fog_*, cascade_*, trail_*, cavern_*...): the same name in every scene."""
    ts = [dict(path=t, scale=1.0, offset=0.0) if isinstance(t, str) else dict(path=t[0], scale=t[1], offset=t[2] if len(t) > 2 else 0.0) for t in targets]
    return dict(id=id, label=label, group=group, min=min, max=max, unit=unit, default=default, value=None, targets=ts, options=list(options),
                show_when=None if show_when is None else dict(param=show_when[0], any_of=[float(v) for v in show_when[1]]), tab=tab, advanced=advanced, **(dict(color=True) if color else {}))

def common_params(sun=None):
    """The base every open scene with a sun offers, with the same ids: the sun's direction (sky tab; `sun` = (azimuth, elevation), it moves
    the sky's sun and the light `sun` together). The map radius and the fog are not here: the panel offers them for any ground (Ground
    surface > Advanced, and the sky tab), animatable as ground/size and ground/fog/*. Pass nothing for a closed room."""
    out = []
    if sun is not None:
        out.append(param("sun_az", "Direction", -180, 180, sun[0], ["sky/clouds/sun_azimuth", "lights/sun/azimuth"], group="Scene sun", unit="°", tab="sky"))
        out.append(param("sun_el", "Height", 5, 85, sun[1], ["sky/clouds/sun_elevation", "lights/sun/elevation"], group="Scene sun", unit="°", tab="sky"))
    return out

def param_color(id, label, default, targets, group=None, tab="ground", advanced=False, show_when=None):
    """A colour setting (tessera_stage::ParamSpec with `color`): a colour picker; `targets` are base paths of a colour whose /r /g /b it writes
    ("scatter/rocks/tint", "scatter/rocks/snow_color"). Not a row of the timeline: animate the channels of the object instead."""
    p = param(id, label, 0, 0xFFFFFF, c(default), targets, group=group, tab=tab, advanced=advanced, show_when=show_when)
    p["color"] = True
    return p

def split_tint(colors):
    """Splits a palette into one colour (`tint`: the brightest of each channel) and the shades of it (light to dark, as colours): for
    scatter(colors=shades, tint=tint), where the tint can then be changed from a single picker and the variety stays."""
    cs = [c(x) for x in colors]
    top = [max((v >> sh) & 255 for v in cs) or 1 for sh in (16, 8, 0)]
    shades = ["#%02x%02x%02x" % tuple(round(((v >> sh) & 255) / t * 255) for sh, t in zip((16, 8, 0), top)) for v in cs]
    return "#%02x%02x%02x" % tuple(top), shades

LAYOUT_KEYS = ("shape", "opening", "opening_dir", "crest", "warp", "ridge", "terracing")

def layout_style(M):
    """The layout and organic fields of a mountain dict M, to pass on to canyon(**...)."""
    return {k: M[k] for k in LAYOUT_KEYS if k in M}

def relief_switch(group="Relief", enabled=True):
    """The switch that turns the shaped relief off (the ground becomes a plain one, flat or with dunes): its group's other settings hide with it."""
    return param("relief_on", "Relief", 0, 1, 1 if enabled else 0, ["ground/style/enabled"], group=group, options=["Off", "On"])

def mountain_params(M, group="Relief"):
    """The panel's settings for the relief (ids relief_*): its layout (valley / ring / half ring "C"), its size and how organic it is.
    M is the scene's MOUNTAINS dict (distance, slope, height, roughness, steps, meander + the layout keys). The fine ones are advanced."""
    g = group
    return [
        relief_switch(g, M.get("enabled", True)),
        param("relief_shape", "Relief shape", 0, 2, M.get("shape", 0), ["ground/style/shape"], group=g, options=["Valley", "Ring range", "C-shaped range"]),
        param("relief_height", "Height", 3, 30, M["height"], ["ground/style/depth"], group=g, unit="r"),
        param("relief_distance", "Distance (valley: half width, range: radius)", 1, 24, M["distance"], ["ground/style/floor_width"], group=g, unit="r"),
        param("relief_slope", "Wall slope", 2, 18, M["slope"], ["ground/style/slope_width"], group=g, unit="r"),
        param("relief_meander", "Meander", 0, 8, M["meander"], ["ground/style/meander"], group=g, unit="r"),
        param("relief_opening", "C opening", 20, 300, M.get("opening", 110), ["ground/style/opening"], group=g, unit="°", show_when=("relief_shape", [2]), advanced=True),
        param("relief_opening_dir", "C orientation", -180, 180, M.get("opening_dir", 0), ["ground/style/opening_dir"], group=g, unit="°", show_when=("relief_shape", [2]), advanced=True),
        param("relief_crest", "Ridge width (ranges)", 0, 10, M.get("crest", 3.0), ["ground/style/crest"], group=g, unit="r", show_when=("relief_shape", [1, 2]), advanced=True),
        param("relief_roughness", "Roughness", 0, 4, M["roughness"], ["ground/style/roughness"], group=g, advanced=True),
        param("relief_steps", "Ledges", 2, 14, M["steps"], ["ground/style/steps"], group=g, advanced=True),
        param("relief_warp", "Warp (less repetitive)", 0, 6, M.get("warp", 0), ["ground/style/warp"], group=g, unit="r", advanced=True),
        param("relief_ridge", "Sharp ridges", 0, 1, M.get("ridge", 0), ["ground/style/ridge"], group=g, advanced=True),
        param("relief_terracing", "Terraces", 0, 1, M.get("terracing", 1), ["ground/style/terracing"], group=g, advanced=True),
    ]

def trail_params(T, gravel=None, group="Path"):
    """The panel's settings for the ground's trail (ids trail_*): a switch (the rest of the group hides with it), where it goes, how wide and
    winding, how it levels the ground under it; `gravel` = the default count of the scatter group `trail_gravel` (on_trail pebbles), if the scene has one."""
    on = ("trail_on", [1])
    out = [
        param("trail_on", "Path", 0, 1, 1 if T.get("enabled", True) else 0, ["ground/trail/enabled"], group=group, options=["Hidden", "Shown"]),
        param("trail_start", "Start", 0, 1, 1 if T.get("from_model") else 0, ["ground/trail/from_model"], group=group, options=["Crosses", "From the model"], show_when=on),
        param("trail_angle", "Direction (angle)", -180, 180, T["angle"], ["ground/trail/angle"], group=group, unit="°", show_when=on),
        param("trail_width", "Width", 0.4, 5, T["width"], ["ground/trail/width"], group=group, unit="r", show_when=on),
        param("trail_meander", "Meander", 0, 14, T["meander"], ["ground/trail/meander"], group=group, unit="r", show_when=on),
        param("trail_length", "Length", 10, 90, T["length"], ["ground/trail/length"], group=group, unit="r", show_when=on),
        param("trail_level", "Levelling of the ground under the path", 0, 1, T["level"], ["ground/trail/level"], group=group, show_when=on),
    ]
    if gravel is not None:
        out.append(param("trail_gravel", "Path gravel: density", 0, 3000, gravel, ["scatter/trail_gravel/count"], group=group, show_when=on))
    return out + [
        param("trail_wave", "Length of a bend", 4, 40, T["wave"], ["ground/trail/wave"], group=group, unit="r", show_when=on, advanced=True),
        param("trail_rough", "Edge unevenness", 0, 1, T["rough"], ["ground/trail/rough"], group=group, show_when=on, advanced=True),
        param("trail_shoulder", "Banks (joining the relief)", 0.2, 6, T["shoulder"], ["ground/trail/shoulder"], group=group, unit="r", show_when=on, advanced=True),
        param("trail_moss", "Moss on the edges", 0, 1, T.get("moss", 1.0), ["ground/trail/moss"], group=group, show_when=on, advanced=True),
        param("trail_clear", "Margin without vegetation", 0, 4, T["clear"], ["ground/trail/clear"], group=group, unit="r", show_when=on, advanced=True),
    ]

def water(level=0.03, color="#2d5a5a", roughness=0.04, hole=3.2, variation=0.7):
    """Water lying on a ground (tessera_stage::WaterSpec): a glossy opaque plane at `level` radii above the ground's base
    (the floor of a shaped ground is about 0 to 0.06) that shows only where the relief is lower: ponds, a flooded floor.
    `hole` radii round the model stay dry. `variation` (0-1.5): fluctuations of blue and black in the water (0 = flat colour). Colours are lit like the scatter's: give it a dark colour."""
    return dict(level=level, color=c(color), roughness=roughness, hole=hole, variation=variation)

def waterfall(id, angle=180, top=0.85, width=0.9, foam=0.7, flow=0.0, pool=1.0, color="#0a2a34", seed=3, enabled=True, variation=1.0, length=0.0):
    """A waterfall that runs down the relief (tessera_stage::WaterfallSpec). It starts on the wall at `angle` degrees round the
    model (0 = toward +Z, the camera's side, turning toward +X), `top` = share (0-1) of the highest ground there, and follows the
    steepest descent over the benches to the floor, where a pool of foam of radius `pool` ends it. `width` at the foot (radii),
    `foam` 0-1, `flow` slides the streaks (key it to run the water). Dark colour: lighting brightens it 2 to 3 times."""
    return dict(id=id, enabled=enabled, angle=angle, top=top, width=width, foam=foam, flow=flow, pool=pool, variation=variation, length=length, color=c(color), seed=seed)

def waterfall_params(f, group, id, only=None, show_when=None):
    """The panel's settings for one waterfall: where it starts, how wide and white, and the flow (key it to run the water)."""
    spec = [("angle", "Position (angle around the model)", -180, 360, "°"), ("top", "Starting height", 0.2, 1, None), ("width", "Width", 0.1, 3, "r"),
            ("foam", "Foam", 0, 1, None), ("flow", "Flow (scroll it)", 0, 60, None), ("pool", "Foam pool", 0, 3, "r"), ("length", "Length (0 = to the bottom)", 0, 80, "r"),
            ("variation", "Blue / black variations", 0, 1.5, None)]
    out = [param(f"{id}_{k}", label, lo, hi, f.get(k, 1.0 if k == "variation" else 0), [f"waterfalls/{id}/{k}"], group=group, unit=unit, advanced=k in ("pool", "variation"), show_when=show_when) for k, label, lo, hi, unit in spec if only is None or k in only]
    if only is None or "color" in only:
        out.append(param_color(f"{id}_color", "Water colour", f.get("color", "#0a2a34"), [f"waterfalls/{id}/color"], group=group, advanced=True, show_when=show_when))
    return out

def trail(angle=0.0, length=44.0, width=1.5, meander=4.5, wave=15.0, color="#5a4630", clear=0.6, rough=0.6, level=0.9, shoulder=1.6, seed=5, enabled=True, from_model=False, moss=1.0):
    """A winding path across the ground (tessera_stage::TrailSpec): it runs through the model's centre in the direction `angle`
    (degrees, 0 = toward +Z, the camera's side, turning toward +X), starts narrow on the opposite side and widens. `length` in
    model radii, `meander` = how far it winds sideways, `wave` = length of one winding, `clear` = vegetation-free margin, `rough` 0-1 = how ragged the edges are (a slight raised lip too), `level` 0-1 = how much it LEVELS the ground under it (a smooth, nearly straight slope along its length, whatever the bumps), `shoulder` = width of the banks that blend back to the natural relief.
    `from_model`: only the half that goes toward `angle` (the path starts at the model instead of crossing the scene).
    Dark earth colour: lighting brightens it."""
    return dict(enabled=enabled, angle=angle, length=length, width=width, meander=meander, wave=wave, color=c(color), clear=clear, rough=rough, level=level, shoulder=shoulder, seed=seed, from_model=from_model, moss=moss)

def cavern(radius=9.0, height=6.0, stretch=1.0, belly=0.25, cylinder=0.0, roughness=0.7, scale=1.6, ridge=0.5, colors=("#4a4d50", "#55585b", "#3d4043", "#4d4a44"), glow=0.25, seed=7, enabled=True):
    """A closed chamber round the model (tessera_stage::CavernSpec): a sphere, an ovoid or a cylinder under a dome, seen from the inside, its walls
    rough like rock (relief `roughness` in radii, features of size `scale`, sharp plates `ridge` 0-1), coloured by vertex in layers of `colors`.
    `radius` of the floor plan, `height` of the roof, `stretch` = length along Z over width, `belly` = where it is widest (share of the height),
    `cylinder` 0-1 = from an ovoid to straight walls. `glow` = the light the rock gives off by itself: the AMBIENT light of the decor, which does not
    brighten the model (a hemisphere or ambient light lights the model and the decor alike). Place it with `scene(cavern=...)`."""
    return dict(enabled=enabled, radius=radius, stretch=stretch, height=height, belly=belly, cylinder=cylinder, roughness=roughness, scale=scale,
                ridge=ridge, colors=[c(x) for x in colors], glow=glow, seed=seed)

def fog(start=5.0, end=0.0, density=1.0, color=None, relative=False):
    """Distance fog of a `horizon` ground (tessera_stage::FogSpec). start/end in model radii (end 0 = automatic), density 0-1.
    relative=True: start/end are shares (0-1) of the map radius, so the fog follows the edge of the map. The fog is there to hide the
    horizon and the end of the map: keep it far from the model (start ~0.5, end ~0.92, density 1)."""
    return dict(start=start, end=end, density=density, color=None if color is None else c(color), relative=relative)

def canyon(strata, floor_color, dust_color, **kw):
    """A canyon landscape (see tessera_stage::landscape::CanyonStyle); kw overrides its fields."""
    return {"canyon": dict(strata=[c(x) for x in strata], floor_color=c(floor_color), dust_color=c(dust_color), **kw)}

# --- solids --------------------------------------------------------------------------------------
def solid(id, shape, position, size, color, roughness=0.8, metalness=0.0, emissive=0.0, aim_at=None, on_ground=True, material=None, reflection=0.0):
    return dict(**(dict(reflection=reflection) if reflection else {}), material=material, id=id, shape=shape, position=list(position), size=list(size), aim_at=aim_at, color=c(color),
                roughness=roughness, metalness=metalness, emissive=emissive, follow=None, on_ground=on_ground)

def box(id, position, size, color, **kw):
    """`position` is the centre of the box; `size` is width, height, depth."""
    return solid(id, "box", position, size, color, **kw)

def cylinder(id, position, size, color, **kw):
    """`size` is (diameter, length, diameter), the axis along Y."""
    return solid(id, "cylinder", position, size, color, **kw)

def sphere(id, position, size, color, **kw):
    """A ball (size = diameter on X, Y, Z; unequal values give an ellipsoid)."""
    return solid(id, "sphere", position, size, color, **kw)

def cone(id, position, size, color, **kw):
    """`size` is (base diameter, height, base diameter); `position` is the middle of the height."""
    return solid(id, "cone", position, size, color, **kw)

def scatter(kind, count, colors, size, seed=1, min_radius=5.0, max_radius=16.0, size_var=0.3, width=0.36, snow=0.0,
            snow_color="#f2f5fa", min_gap=1.2, id="", keep_off_trail=True, on_trail=False, on_water=False, stretch=1.0, flat=1.0, heading=0.0, heading_var=1.0, tilt=0.0, tint="#ffffff", points=()):
    """Props modelled as real geometry: "conifer", "boulder", "palm", "tree" (broadleaf), "bush", "pebble" (a small light stone: thousands are fine; with on_trail=True it is gravel on the path). size in model radii (height).
    `id` names the group so that its density and ring can be set from the panel and animated (scatter/<id>/count|min_radius|max_radius|size);
    `stretch`/`flat`/`heading`/`heading_var`/`tilt` shape and orient boulders (long and low, aligned, leaning: drifts, slabs of ice; animatable as scatter/<id>/stretch|flat|heading|heading_var|tilt).
    `tint`: a colour that multiplies `colors` (so `colors` are shades and `tint` the group's colour, one picker: see `param_color` and `split_tint`).
    `keep_off_trail`: the vegetation does not grow on the ground's trail. `on_water`: floats on the ground's water (icebergs: white boulders), only where the sea is deep; nothing without water."""
    return dict(**(dict(points=[[round(x, 2), round(z, 2)] for x, z in points]) if points else {}), id=id, keep_off_trail=keep_off_trail, on_trail=on_trail, on_water=on_water, kind=kind, count=count, seed=seed, min_radius=min_radius, max_radius=max_radius, size=size, size_var=size_var,
                width=width, colors=[c(x) for x in colors], snow=snow, snow_color=c(snow_color), min_gap=min_gap, stretch=stretch, flat=flat, heading=heading, heading_var=heading_var, tilt=tilt, tint=c(tint))

# --- scene ---------------------------------------------------------------------------------------
def rail_fence(id, points, high=0.8, joined=None, post=0.2, color="#b9bec2", post_color="#55595e"):
    """A paddock or meadow fence: posts at `points` and two bars from post to post (`joined[k]`: whether k and k + 1 are linked)."""
    linked = joined or [True] * (len(points) - 1)
    out = [cylinder(f"{id}-post-{k}", [q[0], high / 2, q[1]], [post, high, post], post_color, metalness=0.6)
           for k, q in enumerate(points) if (k < len(linked) and linked[k]) or (k > 0 and linked[k - 1])]
    for k, on in enumerate(linked):
        if on:
            a, b = points[k], points[k + 1]
            for share in (0.55, 0.9):
                y = high * share
                out.append(box(f"{id}-bar-{len(out)}", [(a[0] + b[0]) / 2, y, (a[1] + b[1]) / 2], [post * 1.15, math.dist(a, b), 0.09], color,
                               roughness=0.35, metalness=0.7, aim_at=[b[0], y, b[1]]))
    return out


def scene(lighting, sky, ground=None, walls=(), platform=None, solids=(), exposure=1.0, smooth_normals=True,
          environment_intensity=0.6, scatter=(), params=(), waterfalls=(), cavern=None, spots=()):
    return dict(exposure=exposure, lighting=list(lighting), sky=sky, ground=ground, walls=list(walls), platform=platform,
                solids=list(solids), smooth_normals=smooth_normals, environment_intensity=environment_intensity,
                scatter=list(scatter), params=list(params), waterfalls=list(waterfalls), cavern=cavern,
                **(dict(spots=list(spots), spot=0.0) if spots else {}))

def write(theme, state):
    out = ROOT / theme / "scene.json"
    out.write_text(json.dumps(state, indent=1) + "\n")
    print(f"{theme}: {len(state['solids'])} solids -> {out.relative_to(ROOT.parent)}")

def rng(seed):
    return random.Random(seed)

def ring_positions(r, count, inner, outer, min_gap=0.0, tries=40):
    """`count` points around the origin at distances inner..outer, no two closer than `min_gap`."""
    pts = []
    for _ in range(count * tries):
        if len(pts) >= count:
            break
        a, d = r.uniform(0, 2 * math.pi), math.sqrt(r.uniform(inner * inner, outer * outer))
        p = (d * math.cos(a), d * math.sin(a))
        if all(math.dist(p, q) >= min_gap for q in pts):
            pts.append(p)
    return pts

# --- paint ---------------------------------------------------------------------------------------
# Flat markings on the ground (tessera_stage::PaintSpec), in model radii. Angles in degrees: 0 toward +Z, 90 toward +X.
def paint(id, shape, color="#dddddd", wear=0.0, roughness=0.6, layer=0, material=None):
    return dict(id=id, shape=shape, color=c(color), roughness=roughness, wear=wear, layer=layer, visible=True, material=material)

def p_rect(at, size, angle=0.0):
    return {"rect": dict(at=list(at), size=list(size), angle=angle)}

def p_line(points, width, dash=None):
    return {"line": dict(points=[list(p) for p in points], width=width, dash=None if dash is None else list(dash))}

def p_arrow(at, angle, length, width, head):
    return {"arrow": dict(at=list(at), angle=angle, length=length, width=width, head=list(head))}

def p_chevron(at, angle, width, depth, thickness):
    return {"chevron": dict(at=list(at), angle=angle, width=width, depth=depth, thickness=thickness)}

def p_zebra(at, size, stripe, gap, angle=0.0, slant=0.0):
    return {"zebra": dict(at=list(at), size=list(size), angle=angle, stripe=stripe, gap=gap, slant=slant)}

def p_bays(at, angle, count, width, depth, line, back_line=False):
    return {"bays": dict(at=list(at), angle=angle, count=count, width=width, depth=depth, line=line, back_line=back_line)}

def spot_at(id, x, z, angle=0.0, path=(), along=0.0, open=False, height=0.0):
    """A place where the model can stand (tessera_stage::SpotSpec); a choice of `params` writes `stage/spot` to pick one."""
    return dict(**(dict(path=[[round(v, 2) for v in p] for p in path]) if path else {}), id=id, at=[round(x, 3), round(z, 3)], angle=round(angle, 2),
                **(dict(along=along) if along else {}), **(dict(open=True) if open else {}), **(dict(height=height) if height else {}))

def paint_chevron(id, x, z, half_width, depth, thickness, color, y=0.008, strips=10, roughness=0.55):
    """A floor chevron made of thin parallel strips, so that its point and ends stay clean. The tip is at (x, z) and points
    toward -Z; the arms go back by `depth` over `half_width`; `thickness` is measured along Z."""
    out = []
    step = thickness / strips
    slope = depth / half_width
    width = step / math.hypot(1.0, slope) * 1.08          # across the strip, with a hair of overlap
    for side, sx in (("l", -1), ("r", 1)):
        for i in range(strips):
            z0 = z + (i + 0.5) * step
            a, b = [x, y, round(z0, 4)], [round(x + sx * half_width, 4), y, round(z0 + depth, 4)]
            mid = [round((p + q) / 2, 4) for p, q in zip(a, b)]
            out.append(box(f"{id}-{side}{i}", mid, [round(width, 4), round(math.dist(a, b), 4), 0.006], color, roughness=roughness, aim_at=b))
    return out
