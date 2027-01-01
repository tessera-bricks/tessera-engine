#!/usr/bin/env python3
"""Underground car park, cartoon | family: CLOSED, CARTOON.
A concrete level: worn grey floor with white bays, a driving lane with yellow chevrons, a drain grate and a speed bump;
pillars painted with yellow/black hazard stripes; a concrete ceiling with beams, ventilation duct, cable trays, red
sprinkler pipes, black and white water pipes, and rows of cold neon tubes.
Budget (printed when run): full = every pipe, stripe and tube; light = no flanges, sprinklers or hangers, 2 faces per
pillar; min = floor, walls, ceiling, plain pillars, 2 lights. 8 lights at most (the engine's limit).
Writes scene.json, scene.light.json, scene.min.json.
"""
import json, math, sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from stagelib import *

THEME = "cartoon-parking"
FY = 0.45                      # the floor lies about this far under the model's centre (for the lights)

# --- Settings (model radii) --------------------------------------------------------------------------
HALF = 14.0                    # half size of the level
CEIL = 3.6                     # underside of the slab
PILLAR = 0.8                   # side of a pillar
PILLARS_X = (-6.0, 6.0)
PILLARS_Z = (-10.0, -3.5, 3.5, 10.0)
LANE = 2.9                     # half width of the driving lane (along Z, the model stands in it)
TUBE_I, KEY_I, HEMI_I = 0.85, 3.2, 0.75

# Colours, looked at in the references (palette.json: greys #979a97 / #727772 / #3f4544).
CONCRETE, FLOOR, WALL = "#a8a8a2", "#6f7371", "#c9c8c0"
WHITE, YELLOW, BLACK = "#d9d9d2", "#e8a80c", "#17181a"
RED, PIPE, ZINC, TRAY = "#8e1f16", "#1d1f22", "#8d959a", "#5b6063"

def build(level):
    full, small = level == "full", level == "min"
    S = []

    def add(s):
        S.append(s)
        return s

    def up(s, below):
        """A thing hanging `below` radii under the ceiling."""
        s["position"][1] = round(CEIL - below, 4)
        if s["aim_at"]:
            s["aim_at"][1] = s["position"][1]
        return add(s)

    def pipe(id, axis, at, below, dia, color, length=2 * HALF, **kw):
        """A horizontal pipe along X or Z, `at` = its other coordinate."""
        p = [0, 0, at] if axis == "x" else [at, 0, 0]
        aim = [1, 0, at] if axis == "x" else [at, 0, 1]
        kw.setdefault("roughness", 0.45)
        kw.setdefault("metalness", 0.35)
        return up(cylinder(id, p, [dia, length, dia], color, aim_at=aim, **kw), below)

    def flat(id, x, z, dx, dz, color, h=0.006, **kw):
        """Paint on the floor."""
        kw.setdefault("roughness", 0.55)
        return add(box(id, [x, h / 2, z], [dx, h, dz], color, **kw))

    def stroke(id, a, b, width, color, y=0.007):
        """Paint from a to b (x, z), in any direction."""
        mx, mz = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
        return add(box(id, [mx, y, mz], [width, math.dist(a, b), 0.008], color, roughness=0.55, aim_at=[b[0], y, b[1]]))

    # --- ceiling: slab, beams ------------------------------------------------------------------------
    up(box("ceiling", [0, 0, 0], [2 * HALF + 0.4, 0.3, 2 * HALF + 0.4], CONCRETE, roughness=0.92), -0.15)
    for i, z in enumerate(PILLARS_Z):
        up(box(f"beam-{i}", [0, 0, z], [2 * HALF, 0.34, 0.5], "#8f908b", roughness=0.9), 0.17)
    if not small:
        for i, x in enumerate(PILLARS_X):
            up(box(f"girder-{i}", [x, 0, 0], [0.4, 0.2, 2 * HALF], "#8f908b", roughness=0.9), 0.1)

    # --- ceiling: technical runs ----------------------------------------------------------------------
    if not small:
        up(box("duct", [-3.6, 0, 0], [1.1, 0.42, 2 * HALF], ZINC, roughness=0.32, metalness=0.8), 0.6)
        for k, z in enumerate(range(-12, 13, 3)):
            up(box(f"duct-joint-{k}", [-3.6, 0, z + 0.4], [1.18, 0.5, 0.09], "#737a80", roughness=0.4, metalness=0.8), 0.6)
        for i, x in enumerate((-1.9, 2.3)):
            up(box(f"tray-{i}", [x, 0, 0], [0.42, 0.04, 2 * HALF], TRAY, roughness=0.5, metalness=0.7), 0.56)
            for j, dx in enumerate((-0.21, 0.21)):
                up(box(f"tray-{i}-lip-{j}", [x + dx, 0, 0], [0.03, 0.1, 2 * HALF], TRAY, roughness=0.5, metalness=0.7), 0.52)
        # sprinklers: a red main across and two branches along the lane
        pipe("red-main", "x", -1.6, 0.47, 0.2, RED)
        pipe("red-main-back", "x", 7.2, 0.47, 0.2, RED)
        for i, x in enumerate((-0.9, 3.6)):
            pipe(f"red-branch-{i}", "z", x, 0.3, 0.085, RED)
        for i, x in enumerate((4.4, 4.75)):
            pipe(f"drain-{i}", "z", x, 0.5 + 0.06 * i, 0.19 - 0.07 * i, PIPE, metalness=0.2)
        pipe("water", "x", 1.9, 0.62, 0.14, "#b9bcb8")
        pipe("water-blue", "x", 2.2, 0.62, 0.1, "#1f4f8a")
        pipe("conduit", "z", -5.0, 0.24, 0.05, PIPE)
        # downpipes against two pillars
        for i, (x, z) in enumerate(((PILLARS_X[0] + PILLAR / 2 + 0.1, PILLARS_Z[1]), (PILLARS_X[1] - PILLAR / 2 - 0.1, PILLARS_Z[2]))):
            add(cylinder(f"downpipe-{i}", [x, CEIL / 2, z], [0.14, CEIL, 0.14], PIPE, roughness=0.5))
    if full:
        for k in range(16):
            x = -13.0 + k * 1.75
            for n, z in (("main", -1.6), ("back", 7.2)):
                up(cylinder(f"flange-{n}-{k}", [x, 0, z], [0.27, 0.09, 0.27], "#6f1a13", aim_at=[x + 1, 0, z], roughness=0.5, metalness=0.35), 0.47)
        for i, x in enumerate((-0.9, 3.6)):
            for k in range(11):
                z = -12.5 + k * 2.5
                up(cylinder(f"head-{i}-{k}", [x, 0, z], [0.07, 0.11, 0.07], "#b8b4a8", roughness=0.3, metalness=0.8), 0.39)
        for k in range(9):
            z = -12.0 + k * 3.0
            for i, x in enumerate((-1.9, 2.3, 4.55)):
                up(box(f"hanger-{i}-{k}", [x, 0, z], [0.025, 0.5, 0.025], "#44484b", roughness=0.5, metalness=0.7), 0.26)

    # --- neon tubes ------------------------------------------------------------------------------------
    for i, x in enumerate((-8.5, -2.75, 1.45, 8.5) if not small else (-2.75, 1.45)):
        for k, z in enumerate((-11.5, -6.8, -2.6, 2.6, 6.8, 11.5)):
            if not small:
                up(box(f"fixture-{i}-{k}", [x, 0, z], [0.22, 0.09, 1.7], "#d0d2d0", roughness=0.4, metalness=0.3), 0.6)
            up(box(f"tube-{i}-{k}", [x, 0, z], [0.11, 0.05, 1.6], "#eef6ff", roughness=0.3, emissive=3.2), 0.67)

    # --- pillars ----------------------------------------------------------------------------------------
    pid = 0
    for x in PILLARS_X:
        for z in PILLARS_Z:
            add(box(f"pillar-{pid}", [x, CEIL / 2, z], [PILLAR, CEIL, PILLAR], WALL, roughness=0.75))
            if not small:
                add(box(f"pillar-{pid}-low", [x, 0.55, z], [PILLAR + 0.02, 1.1, PILLAR + 0.02], BLACK, roughness=0.6))
                add(box(f"pillar-{pid}-band", [x, 1.72, z], [PILLAR + 0.02, 0.8, PILLAR + 0.02], YELLOW, roughness=0.6))
                # 45 degree hazard stripes, clipped to each face
                faces = [(0, 1), (0, -1), (1, 1), (1, -1)]
                for axis, side in (faces if full else [(0, -1 if x > 0 else 1), (1, 1)]):
                    w, height, sw = PILLAR, 1.08, 0.15
                    half = w / 2 - sw * 0.36
                    lo, hi = sw * 0.36, height - sw * 0.36
                    for k in range(-1, 4):
                        base = k * 0.42            # the stripe is v = base + u + w/2
                        u0, u1 = max(-half, lo - base - w / 2), min(half, hi - base - w / 2)
                        if u1 - u0 < 0.08:
                            continue
                        def pt(u):
                            v = base + u + w / 2
                            off = side * (w / 2 + 0.018)
                            return [round(x + off, 4), round(v, 4), round(z + u, 4)] if axis == 0 else [round(x + u, 4), round(v, 4), round(z + off, 4)]
                        a, b = pt(u0), pt(u1)
                        mid = [(p + q) / 2 for p, q in zip(a, b)]
                        size = [0.008, math.dist(a, b), sw]
                        add(box(f"stripe-{pid}-{axis}{'p' if side > 0 else 'm'}-{k + 1}", mid, size, YELLOW, aim_at=b, roughness=0.6))
                for j, dz in enumerate((-0.62, 0.62)):
                    add(cylinder(f"guard-{pid}-{j}", [x, 0.13, z + dz], [0.07, PILLAR + 0.5, 0.07], YELLOW, aim_at=[x + 1, 0.13, z + dz], roughness=0.5))
                    for n, dx in enumerate((-0.55, 0.55)):
                        add(cylinder(f"guard-{pid}-{j}-foot-{n}", [x + dx, 0.065, z + dz], [0.07, 0.13, 0.07], BLACK))
            pid += 1

    # --- painted base of the walls -------------------------------------------------------------------
    for name, pos, size in (("back", [0, 0.55, -HALF + 0.04], [2 * HALF, 1.1, 0.06]), ("front", [0, 0.55, HALF - 0.04], [2 * HALF, 1.1, 0.06]),
                            ("left", [-HALF + 0.04, 0.55, 0], [0.06, 1.1, 2 * HALF]), ("right", [HALF - 0.04, 0.55, 0], [0.06, 1.1, 2 * HALF])):
        add(box(f"wainscot-{name}", pos, size, "#c99212", roughness=0.7))

    # --- floor paint ------------------------------------------------------------------------------------
    if not small:
        for i, x in enumerate((-LANE, LANE)):
            flat(f"lane-line-{i}", x, 0, 0.09, 2 * HALF - 1, WHITE)
        for side, sx in (("l", -1), ("r", 1)):
            for k in range(11):
                flat(f"bay-{side}-{k}", sx * (LANE + 2.4), -12.5 + k * 2.5, 4.8, 0.08, WHITE)
        # yellow chevrons beside the model, pointing toward the back
        for k in range(10):
            S.extend(paint_chevron(f"chevron-{k}", -2.0, 10.6 - k * 2.4, 0.5, 0.38, 0.26, YELLOW))
        # white arrow on the other side
        flat("arrow-shaft", 1.95, 5.05, 0.2, 1.9, WHITE, h=0.012)
        S.extend(paint_chevron("arrow-head", 1.95, 3.55, 0.55, 0.62, 0.4, WHITE, y=0.009, strips=14))
        # drain grate
        flat("grate", 0, -7.6, 2 * LANE, 0.3, "#202223", h=0.01, metalness=0.6, roughness=0.45)
        if full:
            for k in range(38):
                flat(f"grate-bar-{k}", -LANE + 0.12 + k * 0.15, -7.6, 0.035, 0.24, "#6d7275", h=0.016, metalness=0.7, roughness=0.4)
        # speed bump
        for k in range(14):
            add(box(f"bump-{k}", [-LANE + 0.21 + k * 0.415, 0.04, 8.2], [0.415, 0.08, 0.34], YELLOW if k % 2 else BLACK, roughness=0.65))
        # wheel stops at the end of the bays
        for side, sx in (("l", -1), ("r", 1)):
            for k in range(10):
                z = -11.25 + k * 2.5
                for n in range(5):
                    add(box(f"stop-{side}-{k}-{n}", [sx * (LANE + 4.2), 0.06, z - 0.48 + n * 0.24], [0.16, 0.12, 0.24], YELLOW if n % 2 == 0 else BLACK, roughness=0.65))
        # fire cabinets
        for i, x in enumerate((-4.0, 5.0)):
            add(box(f"cabinet-{i}", [x, 1.45, -HALF + 0.14], [0.8, 1.1, 0.24], "#9c1d15", roughness=0.4))
            add(box(f"cabinet-{i}-sign", [x, 2.3, -HALF + 0.09], [0.42, 0.42, 0.04], "#e9e9e4", emissive=0.5))
        # exit ramp door
        add(box("door", [0, 1.35, -HALF + 0.08], [4.6, 2.7, 0.1], "#2c3033", roughness=0.6, metalness=0.4))
        for k in range(9):
            add(box(f"door-rib-{k}", [0, 0.2 + k * 0.3, -HALF + 0.15], [4.6, 0.04, 0.05], "#4a5054", roughness=0.5, metalness=0.5))
        for k, x in enumerate((-2.42, 2.42)):
            add(box(f"door-jamb-{k}", [x, 1.4, -HALF + 0.17], [0.22, 2.8, 0.16], YELLOW, roughness=0.6))
        add(box("exit-sign", [0, 3.0, -HALF + 0.12], [1.3, 0.34, 0.06], "#17804a", emissive=1.6))

    tube_h = CEIL - 0.85 - FY
    lights = [hemisphere("#e4ecf2", "#a7a9a4", intensity=HEMI_I),
              spot("key", [1.45, tube_h, 2.6], [0, -0.2, 0], angle=42, penumbra=0.8, color="#eef5ff", intensity=KEY_I, shadow=True)]
    spots = [(-2.75, -2.6), (1.45, -6.8), (-2.75, 6.8), (8.5, -2.6), (-8.5, 2.6), (-2.75, -11.5)]
    for i, (x, z) in enumerate(spots[: 1 if small else 6]):
        lights.append(point(f"tube-light-{i}", [x, tube_h, z], color="#e6f0ff", intensity=TUBE_I))

    wall_tex = tex(WALL, "concrete", tile_size=300, bump=0.35, roughness=0.82)
    walls = [wall(f"wall-{s}", s, wall_tex, width=2 * HALF, height=CEIL, distance=HALF) for s in ("back", "front", "left", "right")]
    return scene(lighting=lights, sky=sky_color("#202324"),
                 ground=ground(tex(FLOOR, "concrete", tile_size=340, bump=0.25, roughness=0.5, anti_tiling=True),
                               size=HALF, shape="square", reflection=0.16, reflection_blur=1.4),
                 walls=walls, solids=S, exposure=0.92, environment_intensity=0.3, params=params() if full else ())

def params():
    # No ceiling height setting: a parameter cannot write `aim_at`, so the horizontal pipes would tilt.
    return [
        param("light_hemi", "Ambient light on the model", 0, 3, HEMI_I, ["lights/sky/intensity"], group="Light", tab="structure"),
        param("light_tubes", "Neon tubes: light", 0, 5, TUBE_I, ["lights/tube-light*/intensity"], group="Light", tab="structure"),
        param("light_key", "Spotlight on the model", 0, 12, KEY_I, ["lights/key/intensity"], group="Light", tab="structure"),
        param("floor_reflection", "Wet floor", 0, 0.8, 0.16, ["ground/reflection"], group="Ground"),
    ]

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    for level, name in (("full", "scene.json"), ("light", "scene.light.json"), ("min", "scene.min.json")):
        state = build(level)
        (here / name).write_text(json.dumps(state, indent=1) + "\n")
        print(f"{THEME} {level}: {len(state['solids'])} solids, {len(state['lighting'])} lights -> {name}")
