"""The settings the sky decors share (aerial, space): one to three suns and up to three neighbour planets."""
from stagelib import c, param

def extra_sun(azimuth, elevation, size, color):
    return dict(azimuth=azimuth, elevation=elevation, size=size, color=c(color))

def sun_params(SUN, SUN2, SUN3, low=-5):
    """The number of suns, then each one's direction (and size and colour past the first). `low`: how low a sun goes."""
    params = [
        # "Suns" is the number of the chosen option: 0 is one sun
        param("sun_count", "Number of suns", 0, 2, 0, [("sky/aerial/suns", 1.0, 1.0), ("lights/sun2/enabled", 1.0, 0.0), ("lights/sun3/enabled", 1.0, -1.0)],
              group="Suns", options=["One", "Two", "Three"], tab="sky"),
        param("sun_az", "Direction", -180, 180, SUN[0], ["sky/sun_azimuth", "lights/sun/azimuth"], group="First sun", unit="°", tab="sky"),
        param("sun_el", "Height", low, 85, SUN[1], ["sky/sun_elevation", "lights/sun/elevation"], group="First sun", unit="°", tab="sky"),
    ]
    for n, (name, (az, el), size, color) in enumerate((("Second sun", SUN2, 0.8, "#ffb070"), ("Third sun", SUN3, 0.5, "#9fc4ff"))):
        i = n + 2
        shown = ("sun_count", [1, 2] if i == 2 else [2])
        params += [
            param(f"sun{i}_az", "Direction", -180, 180, az, [f"sky/aerial/sun{i}/azimuth", f"lights/sun{i}/azimuth"], group=name, unit="°", tab="sky", show_when=shown),
            param(f"sun{i}_el", "Height", low, 85, el, [f"sky/aerial/sun{i}/elevation", f"lights/sun{i}/elevation"], group=name, unit="°", tab="sky", show_when=shown),
            param(f"sun{i}_size", "Sun size", 0.2, 5, size, [f"sky/aerial/sun{i}/size"], group=name, tab="sky", show_when=shown),
            param(f"sun{i}_color", "Colour", 0, 1, c(color), [f"sky/aerial/sun{i}/color", f"lights/sun{i}/color"], group=name, tab="sky", show_when=shown, color=True),
        ]
    return params

def planet_params(PLANETS):
    """`PLANETS`: kind, size, direction, height, fade and variation of what each of the three starts from."""
    params = []
    params.append(param("planet_count", "Planets", 0, 3, 0, ["sky/aerial/planet_count"], group="Neighbour planets",
                        options=["None", "One", "Two", "Three"], tab="sky"))
    for i, (group, (kind, size, az, el, haze, seed)) in enumerate(zip(("First planet", "Second planet", "Third planet"), PLANETS)):
        n, G, shown = i + 1, f"sky/aerial/planets/{i}", ("planet_count", list(range(i + 1, 4)))

        def of(key, label, lo, hi, default, target, **kw):
            return param(f"planet{n}_{key}", label, lo, hi, default, [(f"{G}/{target}", 0.01 if target in ("cover", "lights", "crater_amount", "explode", "asteroid") else 1.0)], group=group, tab="sky", **{"show_when": shown, **kw})

        params += [
            of("kind", "Kind", 0, 7, kind, "kind", options=["Gas giant", "Earth-like", "Cratered", "Lava", "City", "Bionic", "Crystallised", "Crystal"]),
            of("cover", "City cover", 0, 100, 55, "cover", unit="%", show_when=(f"planet{n}_kind", [4])),
            of("facets", "Facets", 0, 4, 0, "facets", options=["Hexagons", "Pentagons", "Triangles", "Squares", "Mixed"], show_when=(f"planet{n}_kind", [6])),
            of("lights", "Lights on", 0, 100, 60, "lights", unit="%", show_when=(f"planet{n}_kind", [4, 5, 6, 7])),
            of("shards", "Crystals", 0, 32, 20, "shards", show_when=(f"planet{n}_kind", [7])),
            of("shard_length", "Crystal length", 0, 1, 0.5, "shard_length", show_when=(f"planet{n}_kind", [7])),
            of("asteroid", "Asteroid", 0, 100, 0, "asteroid", unit="%"),
            of("size", "Planet size", 1, 45, size, "size", unit="°"),
            of("az", "Direction", -180, 180, az, "azimuth", unit="°"),
            of("el", "Height", -40, 70, el, "elevation", unit="°"),
            of("swirl", "Swirls", 0, 1, 0.5, "swirl"),
            of("seed", "Variation", 0, 20, seed, "seed"),
            of("rotation", "Rotation", -180, 180, 0, "rotation", unit="°"),
            of("axis_roll", "Axis lean", -180, 180, 19, "axis_roll", unit="°"),
            of("axis_tilt", "Axis towards you", -90, 90, 0, "axis_tilt", unit="°"),
            of("guide", "Show the axis", 0, 1, 0, "axis_guide", options=["Hidden", "Shown"]),
            of("explode", "Explosion", 0, 100, 0, "explode", unit="%"),
            of("pieces", "Pieces", 5, 24, 14, "pieces"),
            of("haze", "Fade in the air", 0, 1, haze, "haze"),
            of("craters", "Crater count", 0, 100, 60, "crater_amount", unit="%", show_when=(f"planet{n}_kind", [2])),
            of("crater_shape", "Crater shape", 0, 1, 0.4, "crater_shape", show_when=(f"planet{n}_kind", [2])),
            of("crater_spread", "Crater sizes", 0, 1, 0.6, "crater_spread", show_when=(f"planet{n}_kind", [2])),
            of("ring", "Rings", 0, 2, 0, "ring", options=["None", "Dust", "Stations"]),
            of("ring_style", "Station build", 0, 4, 0, "ring_style", options=["Docks", "Rails", "Solar panels", "Modules", "Truss"], show_when=(f"planet{n}_ring", [2])),
            of("ring_size", "Ring diameter", 1.15, 3.0, 1.55, "ring_size", show_when=(f"planet{n}_ring", [1, 2])),
            of("ring_width", "Ring width", 0.02, 1.2, 0.35, "ring_width", show_when=(f"planet{n}_ring", [1, 2])),
            of("ring_thickness", "Ring thickness", 0, 0.2, 0.02, "ring_thickness", show_when=(f"planet{n}_ring", [1, 2])),
            of("ring_tilt", "Ring tilt", 0, 90, 14, "ring_tilt", unit="°", show_when=(f"planet{n}_ring", [1, 2])),
            of("ring_roll", "Ring lean", -180, 180, 20, "ring_roll", unit="°", show_when=(f"planet{n}_ring", [1, 2])),
            dict(id=f"planet{n}_align", label="Align ring to axis", group=group, min=0, max=100000, unit=None, default=0, value=None,
                 targets=[], options=[], show_when=dict(param=f"planet{n}_ring", any_of=[1.0, 2.0]), tab="sky", advanced=False,
                 align=dict(axis_tilt=f"planet{n}_axis_tilt", axis_roll=f"planet{n}_axis_roll", ring_tilt=f"planet{n}_ring_tilt", ring_roll=f"planet{n}_ring_roll")),
            of("palette", "Colours", 0, 1, 0, "own_colors", options=["Natural", "Chosen"]),
            dict(id=f"planet{n}_shuffle", label="Random colours", group=group, min=0, max=100000, unit=None, default=0, value=None,
                 targets=[], options=[], tab="sky", advanced=False, show_when=dict(param=f"planet{n}_palette", any_of=[1.0]),
                 shuffle=dict(colors=[f"planet{n}_color_{k}" for k in "abc"], param=f"planet{n}_kind", any_of=[3.0, 4.0, 5.0, 6.0, 7.0])),
        ]
        # the pickers show once the colours are chosen; the group itself is already tied to the count
        params += [of(f"color_{k}", label, 0, 1, c(color), f"color_{k}", color=True, show_when=(f"planet{n}_palette", [1]))
                   for k, label, color in (("a", "First colour", "#b5653a"), ("b", "Second colour", "#e8c79a"), ("c", "Third colour", "#6d3b4f"))]
    return params
