#!/usr/bin/env python3
"""Underground car park | family: CLOSED, REALISTIC.
Bare and painted concrete, desaturated: a light resin driving lane with worn yellow chevrons, dark bays with scuffed
white lines and oil stains; off-white pillars on grey plinths with chipped corner guards; a raw slab with
formwork joints, beams, conduits, smoke detectors, red sprinkler pipes, cable trays and neon tubes.
The cartoon version of the same level is `cartoon-parking`.
Writes scene.json, scene.light.json, scene.min.json. 8 lights at most (the engine's limit).
"""
import json, math, random, sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from stagelib import *

THEME = "parking"
FY = 0.45                      # the floor lies about this far under the model's centre (for the lights)

# --- Settings (model radii) --------------------------------------------------------------------------
# The level is drawn in design units, then everything is scaled by SCALE into model radii. A car is about 1.6 radii
# long (4.4 m), so 1 radius = 2.75 m and 1 design unit = 1.1 m: bays of 2.75 x 5 m, a ceiling at 5.5 m (higher than
# a real one so that the camera has room).
SCALE = 0.4
HX = 12.9                      # half width of the level: the side walls, just behind the second row of bays
HZ = 22.5                      # half length: the end walls
CEIL = 5.0                     # underside of the slab
PILLAR = 0.55
PILLARS_X = (-7.92, 7.92)      # between the two rows of bays
PILLARS_Z = (-16.25, -6.25, 3.75, 13.75)     # on bay lines, every fourth bay
LANE = 3.3                     # half width of the driving lane
BAY = 2.5                      # width of a parking bay
TUBE_I, KEY_I, HEMI_I = 0.8, 2.0, 1.05
WEAR, WET, CRACKS, STAINS = 0.45, 0.2, 0.25, 0.4          # the floor's concrete

SLAB, BEAM, JOINT = "#8f8e88", "#83827c", "#5f5f5b"
WALL, PLASTER, PLINTH = "#a9a8a1", "#cfcdc4", "#6c6e6c"
RESIN, DARK, LINE, YELLOW = "#83857f", "#45484a", "#b9b8ae", "#c4951f"
RED, PIPE, ZINC, TRAY = "#7a281f", "#242628", "#7f868a", "#565b5e"

def shrink(s):
    for key in ("position", "size", "aim_at"):
        if s[key]:
            s[key] = [round(v * SCALE, 5) for v in s[key]]

def build(level):
    full, small = level == "full", level == "min"
    S, rnd = [], random.Random(11)

    def add(s):
        S.append(s)
        return s

    def hung(s, below):
        s["position"][1] = round(CEIL - below, 4)
        if s["aim_at"]:
            s["aim_at"][1] = s["position"][1]
        return add(s)

    def pipe(id, axis, at, below, dia, color, **kw):
        p = [0, 0, at] if axis == "x" else [at, 0, 0]
        aim = [1, 0, at] if axis == "x" else [at, 0, 1]
        kw.setdefault("roughness", 0.55)
        kw.setdefault("metalness", 0.25)
        return hung(cylinder(id, p, [dia, 2 * (HX if axis == "x" else HZ), dia], color, aim_at=aim, **kw), below)

    marks = []                 # flat paint on the floor

    def mark(id, shape, color, wear=0.0, layer=1, roughness=0.6):
        """Paint, drawn in design units like the rest."""
        k = next(iter(shape))
        body = dict(shape[k])
        for key in ("at", "size", "head"):
            if key in body:
                body[key] = [round(v * SCALE, 4) for v in body[key]]
        for key in ("width", "length", "depth", "thickness", "line", "stripe", "gap"):
            if key in body:
                body[key] = round(body[key] * SCALE, 4)
        if body.get("points"):
            body["points"] = [[round(v * SCALE, 4) for v in p] for p in body["points"]]
        marks.append(paint(id, {k: body}, color, wear=wear, roughness=roughness, layer=layer))

    # --- slab, formwork joints, beams -----------------------------------------------------------------
    hung(box("ceiling", [0, 0, 0], [2 * HX + 0.4, 0.3, 2 * HZ + 0.4], SLAB, roughness=0.97), -0.15)
    for i, z in enumerate(PILLARS_Z):
        hung(box(f"beam-{i}", [0, 0, z], [2 * HX, 0.36, 0.46], BEAM, roughness=0.95), 0.18)
    if not small:
        for i, x in enumerate(PILLARS_X):
            hung(box(f"girder-{i}", [x, 0, 0], [0.34, 0.18, 2 * HZ], BEAM, roughness=0.95), 0.09)
    # --- services -------------------------------------------------------------------------------------
    if not small:
        hung(box("duct", [-3.7, 0, 0], [1.0, 0.36, 2 * HZ], ZINC, roughness=0.5, metalness=0.7), 0.56)
        for k, z in enumerate(range(-32, 33, 4)):
            hung(box(f"duct-joint-{k}", [-3.7, 0, z + 0.3], [1.06, 0.42, 0.06], "#62686c", roughness=0.55, metalness=0.7), 0.56)
        for i, x in enumerate((-1.7, 2.1)):
            hung(box(f"tray-{i}", [x, 0, 0], [0.34, 0.025, 2 * HZ], TRAY, roughness=0.6, metalness=0.6), 0.52)
            for j, dx in enumerate((-0.17, 0.17)):
                hung(box(f"tray-{i}-lip-{j}", [x + dx, 0, 0], [0.022, 0.08, 2 * HZ], TRAY, roughness=0.6, metalness=0.6), 0.49)
            for j, dx in enumerate((-0.08, 0.02, 0.09)):
                pipe(f"cable-{i}-{j}", "z", x + dx, 0.49, 0.045, ("#1b1c1e", "#2a2c2f", "#8b8d8a")[j], metalness=0.0)
        pipe("red-main", "x", -1.9, 0.46, 0.17, RED)
        pipe("red-main-back", "x", 7.6, 0.46, 0.17, RED)
        for i, x in enumerate((-0.7, 3.5, -7.9, 8.0)):
            pipe(f"red-branch-{i}", "z", x, 0.3, 0.065, RED)
        for i, x in enumerate((4.2, 4.5)):
            pipe(f"drain-{i}", "z", x, 0.46 + 0.05 * i, 0.17 - 0.06 * i, PIPE)
        pipe("water", "x", 2.0, 0.58, 0.11, "#9a9d98")
        for i, z in enumerate((-7.6, 0.9, 5.9)):
            pipe(f"conduit-{i}", "x", z, 0.035, 0.035, "#55585a")
        for i, (x, z) in enumerate(((-7.92 + PILLAR / 2 + 0.08, -6.25), (7.92 - PILLAR / 2 - 0.08, 3.75))):
            add(cylinder(f"downpipe-{i}", [x, CEIL / 2, z], [0.12, CEIL, 0.12], PIPE, roughness=0.55))
            for k, y in enumerate((0.7, 2.2, 3.7)):
                add(box(f"downpipe-{i}-clip-{k}", [x, y, z], [0.17, 0.045, 0.17], ZINC, roughness=0.5, metalness=0.7))
    if full:
        for k in range(20):
            x = -32.0 + k * 3.35
            for n, z in (("main", -1.9), ("back", 7.6)):
                hung(cylinder(f"flange-{n}-{k}", [x, 0, z], [0.225, 0.07, 0.225], "#5f1f19", aim_at=[x + 1, 0, z], roughness=0.6, metalness=0.25), 0.46)
        for i, x in enumerate((-0.7, 3.5)):
            for k in range(18):
                z = -30.0 + k * 3.5
                hung(cylinder(f"head-{i}-{k}", [x, 0, z], [0.055, 0.09, 0.055], "#9d998e", roughness=0.4, metalness=0.8), 0.37)
        for k, (x, z) in enumerate(((-2.6, -6.0), (1.0, -1.0), (3.1, 5.4), (-2.6, 3.0), (7.0, 0.0), (-7.0, -7.5))):
            hung(cylinder(f"detector-base-{k}", [x, 0, z], [0.22, 0.04, 0.22], "#c4c3bb", roughness=0.6), 0.02)
            hung(cylinder(f"detector-{k}", [x, 0, z], [0.13, 0.08, 0.13], "#d6d4ca", roughness=0.5), 0.075)
        for k in range(14):
            z = -31.0 + k * 4.8
            for i, x in enumerate((-1.7, 2.1, 4.35)):
                hung(box(f"hanger-{i}-{k}", [x, 0, z], [0.018, 0.48, 0.018], "#3f4245", roughness=0.5, metalness=0.7), 0.25)

    # --- neon tubes ------------------------------------------------------------------------------------
    for i, x in enumerate((-8.0, -2.65, 1.3, 8.0) if not small else (-2.65, 1.3)):
        for k, z in enumerate((-21.0, -13.0, -5.0, 3.0, 11.0, 19.0)):
            if not small:
                hung(box(f"fixture-{i}-{k}", [x, 0, z], [0.17, 0.08, 1.45], "#b8bab6", roughness=0.5, metalness=0.2), 0.56)
                for j, dz in enumerate((-0.74, 0.74)):
                    hung(box(f"fixture-{i}-{k}-cap-{j}", [x, 0, z + dz], [0.19, 0.13, 0.06], "#77797a", roughness=0.5), 0.58)
            hung(box(f"tube-{i}-{k}", [x, 0, z], [0.08, 0.045, 1.38], "#f4f7f2", roughness=0.3, emissive=2.6), 0.62)

    # --- pillars ----------------------------------------------------------------------------------------
    pid = 0
    for x in PILLARS_X:
        for z in PILLARS_Z:
            add(box(f"pillar-{pid}", [x, CEIL / 2, z], [PILLAR, CEIL, PILLAR], PLASTER, roughness=0.88))
            if not small:
                add(box(f"pillar-{pid}-contact", [x, 0.012, z], [PILLAR + 0.26, 0.024, PILLAR + 0.26], "#35373a", roughness=1.0))
                add(box(f"pillar-{pid}-plinth", [x, 0.2, z], [PILLAR + 0.14, 0.4, PILLAR + 0.14], PLINTH, roughness=0.8))
                add(box(f"pillar-{pid}-lip", [x, 0.415, z], [PILLAR + 0.09, 0.03, PILLAR + 0.09], "#7b7d7a", roughness=0.8))
                add(box(f"pillar-{pid}-band", [x, 2.05, z], [PILLAR + 0.012, 0.34, PILLAR + 0.012], mix(YELLOW, PLASTER, 0.12), roughness=0.75))
                # rubber corner guards, black and yellow
                for c, (cx, cz) in enumerate(((-1, -1), (-1, 1), (1, -1), (1, 1))):
                    if not full and c % 2:
                        continue
                    for n in range(6):
                        add(box(f"guard-{pid}-{c}-{n}", [x + cx * PILLAR / 2, 0.5 + n * 0.14, z + cz * PILLAR / 2], [0.085, 0.14, 0.085],
                                YELLOW if n % 2 == 0 else "#222325", roughness=0.7))
            pid += 1

    # --- walls: plinth, contact, fittings ---------------------------------------------------------------
    for name, x, z, dx, dz in (("back", 0, -1, 2 * HX, 0), ("front", 0, 1, 2 * HX, 0), ("left", -1, 0, 0, 2 * HZ), ("right", 1, 0, 0, 2 * HZ)):
        def band(id, depth, height, y, color, roughness=0.85):
            add(box(f"{id}-{name}", [x * (HX - depth / 2), y, z * (HZ - depth / 2)], [dx or depth, height, dz or depth], color, roughness=roughness))
        band("wainscot", 0.05, 0.62, 0.31, PLINTH)
        band("wall-contact", 0.16, 0.018, 0.009, "#35373a", 1.0)
        band("wall-head", 0.06, 0.24, CEIL - 0.12, "#8a8983")
    if not small:
        for i, x in enumerate((-9.0, 9.0)):
            add(box(f"wall-pilaster-{i}", [x, CEIL / 2, -HZ + 0.13], [0.6, CEIL, 0.26], "#9d9c95", roughness=0.9))
        for i, x in enumerate((-3.9, 4.6)):
            add(box(f"cabinet-{i}", [x, 1.25, -HZ + 0.12], [0.7, 0.95, 0.2], "#84231b", roughness=0.5))
            add(box(f"cabinet-{i}-door", [x, 1.25, -HZ + 0.23], [0.6, 0.85, 0.02], "#93291f", roughness=0.35))
            add(box(f"cabinet-{i}-handle", [x + 0.22, 1.25, -HZ + 0.25], [0.04, 0.18, 0.02], ZINC, metalness=0.8, roughness=0.4))
        add(box("door-void", [0, 1.3, -HZ + 0.04], [4.6, 2.6, 0.06], "#1d1f21", roughness=0.9))
        for k in range(17):
            add(box(f"door-slat-{k}", [0, 0.09 + k * 0.152, -HZ + 0.11], [4.5, 0.135, 0.05], "#686e71" if k % 2 else "#62686b", roughness=0.5, metalness=0.6))
        for k, x in enumerate((-2.36, 2.36)):
            add(box(f"door-jamb-{k}", [x, 1.35, -HZ + 0.15], [0.16, 2.7, 0.14], "#4b4f52", roughness=0.5, metalness=0.6))
        add(box("door-head", [0, 2.82, -HZ + 0.17], [4.9, 0.3, 0.2], "#555a5d", roughness=0.5, metalness=0.6))
        add(box("exit-sign", [0, 3.14, -HZ + 0.12], [0.8, 0.24, 0.05], "#1f7a4c", emissive=1.3))

    # --- floor: bays, lines, wear -----------------------------------------------------------------------
    if not small:
        bay_in, row = LANE + 0.12, 4.5
        lines = [-1.25 + n * BAY for n in range(-8, 10)]                     # the model is not on a line
        mid, span = (lines[0] + lines[-1]) / 2, lines[-1] - lines[0]
        for side, sx in (("l", -1), ("r", 1)):
            mark(f"bays-{side}", p_rect((sx * (bay_in + row), mid), (2 * row, span)), DARK, wear=0.25, layer=0, roughness=0.55)
            mark(f"lane-line-{side}", p_line([(sx * LANE, -HZ + 1), (sx * LANE, HZ - 1)], 0.09), LINE, wear=0.45)
            mark(f"bay-lines-{side}", p_bays((sx * (bay_in + row), mid), sx * 90, len(lines) - 1, BAY, 2 * row - 0.2, 0.09), LINE, wear=0.45)
            mark(f"back-line-{side}", p_line([(sx * (bay_in + row), lines[0]), (sx * (bay_in + row), lines[-1])], 0.09), LINE, wear=0.45)
            for k, z in enumerate(lines[:-1]):
                for r, stop_x in enumerate((bay_in + row - 0.5, bay_in + row + 0.5)):
                    # one bar a bay, as wide as a car's track, with a yellow band in the middle
                    add(box(f"stop-{side}-{r}-{k}", [sx * stop_x, 0.055, z + BAY / 2], [0.17, 0.11, 1.6], "#27282a", roughness=0.75))
                    if full:
                        add(box(f"stop-{side}-{r}-{k}-mark", [sx * stop_x, 0.112, z + BAY / 2], [0.175, 0.008, 0.45], YELLOW, roughness=0.6))
        for k in range(9):
            mark(f"chevron-{k}", p_chevron((-1.75, 10.4 - k * 2.7), 180, 1.1, 0.3, 0.22), YELLOW, wear=0.3)
        mark("arrow", p_arrow((1.7, 4.3), 180, 2.3, 0.17, (0.92, 0.85)), LINE, wear=0.35)
        mark("grate-bed", p_rect((0, -8.6), (2 * LANE - 0.1, 0.24)), "#26282a", layer=1, roughness=0.5)
        mark("grate-bars", p_zebra((0, -8.6), (2 * LANE - 0.2, 0.2), 0.03, 0.092), "#63686a", layer=2, roughness=0.4)
    tube_h = CEIL - 0.8 - FY
    lights = [hemisphere("#dfe3e2", "#8f8c84", intensity=HEMI_I),
              spot("key", [1.3, tube_h, 2.8], [0, -0.3, 0], angle=46, penumbra=0.9, color="#fff6e8", intensity=KEY_I, shadow=True)]
    spots = [(-2.65, -5.0), (1.3, -13.0), (-2.65, 11.0), (8.0, -5.0), (-8.0, 3.0), (1.3, -21.0)]
    for i, (x, z) in enumerate(spots[: 1 if small else 6]):
        lights.append(point(f"tube-light-{i}", [x, tube_h, z], color="#f1f4e8", intensity=TUBE_I))

    wall_tex = tex(WALL, roughness=0.95, material=None if small else material(wear=0.35, joints=0.9, cracks=0.08, stains=0.2))
    walls = [wall(f"wall-{s}", s, wall_tex, width=2 * (HX if s in ("back", "front") else HZ), height=CEIL, distance=HZ if s in ("back", "front") else HX) for s in ("back", "front", "left", "right")]
    S = [s for s in S if abs(s["position"][0]) <= HX + 0.3 and abs(s["position"][2]) <= HZ + 0.3]     # nothing behind the walls
    for s in S:
        shrink(s)
        if not small and s["id"].startswith(("ceiling", "beam", "girder", "pillar")) and s["color"] in [int(h[1:], 16) for h in (SLAB, BEAM, PLASTER, PLINTH)]:
            s["material"] = material(wear=0.4, stains=0.2, cracks=0.2 if s["id"] == "ceiling" else 0.0)
    for l in lights:
        for kind in l["kind"].values() if isinstance(l["kind"], dict) else ():
            for key in ("position", "target"):
                if key in kind:
                    kind[key] = [round(v * SCALE - (FY * (1 - SCALE) if i == 1 else 0), 4) for i, v in enumerate(kind[key])]
    for w in walls:
        for key in ("width", "height", "distance"):
            w[key] = round(w[key] * SCALE, 4)
    return scene(lighting=lights, sky=sky_color("#1b1d1c"),
                 ground=ground(tex(RESIN, roughness=0.55, material=None if small else material(wear=WEAR, wet=WET, joints=1.6, cracks=CRACKS, stains=STAINS)),
                               size=HZ * SCALE, shape="square", paint=marks, reflection=0.14, reflection_blur=2.2),
                 walls=walls, solids=S, exposure=0.95, environment_intensity=0.25, params=params() if full else ())

def params():
    # No ceiling height setting: a parameter cannot write `aim_at`, so the horizontal pipes would tilt.
    return [
        param("light_hemi", "Ambient light on the model", 0, 3, HEMI_I, ["lights/sky/intensity"], group="Light", tab="structure"),
        param("light_tubes", "Neon tubes: light", 0, 5, TUBE_I, ["lights/tube-light*/intensity"], group="Light", tab="structure"),
        param("light_key", "Spotlight on the model", 0, 12, KEY_I, ["lights/key/intensity"], group="Light", tab="structure"),
        param("floor_wear", "Worn floor", 0, 1, WEAR, ["ground/texture/material/wear"], group="Ground"),
        param("floor_wet", "Puddles", 0, 1, WET, ["ground/texture/material/wet"], group="Ground"),
        param("floor_cracks", "Cracks", 0, 1, CRACKS, ["ground/texture/material/cracks"], group="Ground"),
        param("floor_stains", "Stains", 0, 1, STAINS, ["ground/texture/material/stains"], group="Ground"),
        param("floor_reflection", "Floor gloss", 0, 0.8, 0.14, ["ground/reflection"], group="Ground"),
    ]

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    for level, name in (("full", "scene.json"), ("light", "scene.light.json"), ("min", "scene.min.json")):
        state = build(level)
        (here / name).write_text(json.dumps(state, indent=1) + "\n")
        print(f"{THEME} {level}: {len(state['solids'])} solids, {len(state['lighting'])} lights -> {name}")
