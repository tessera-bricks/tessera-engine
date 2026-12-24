#!/usr/bin/env python3
"""Desert cavern | family: CLOSED, REALISTIC.
Inspired by image_inspiration/ricardo-gomez-angel-sXxwbzfNdR4-unsplash.jpg, corrected: an ovoid CHAMBER (sphere, ovoid or cylinder
under a dome, as chosen) whose walls and roof are rough and noisy like rock (dark banded slate, darker hollows, sharp plates),
a DESERT FLOOR (packed earth, bumps and ripples, pebbles: the same as the `desert` preset), and a ring of amber floodlights at the
foot of the walls washing the rock.
Lighting: the rock gives off its own light (`cavern.glow`) = the AMBIENT light of the setting, which does not light the model;
the hemisphere stays weak so that the model is not over-exposed.
Budget: full = 6 solids (lamps) + 70 stones + 1 rock shell (~16,000 vertices), 8 lights at most; light = 4 lamps; min = shell + flat ground.
Writes scene.json, scene.light.json, scene.min.json.
"""
import json, math, sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from stagelib import *

THEME = "desert-cavern"

# Colours read from the photo (palette.json): rock #23241f / #202019 (lightened here: the place is dimly lit), amber glow #8b7759.
SLATE = ["#4a4d50", "#55585b", "#3d4043", "#4d4a44", "#5f6366"]
AMBER = "#ffa23f"
FY = 0.45                          # the floor is ~0.45 radius below the model's centre (for the lights, placed from the centre)

# --- Settings (model radii) --------------------------------------------------------------------------
CAVERN = dict(radius=10.0, height=6.5, stretch=1.2, belly=0.3, cylinder=0.0, roughness=1.1, scale=2.6, ridge=0.7, glow=0.3)
GROUND = dict(relief=0.5, relief_scale=3.5, variation=0.5, glow=0.3)            # as in the desert: bumps and ripples
LAMPS = [30, 90, 150, 210, 270, 330]                                  # angles (degrees) of the floodlights on the ring
LAMP_I, HEMI_I = 1.3, 1.5
RING = 0.8                                                            # the floodlight is at 80 % of the radius, its light aimed at the wall

def cs(a):
    """Rounded cos and sin: cos(90 deg) = 6e-17 would not survive the JSON round trip exactly."""
    return round(math.cos(a), 6), round(math.sin(a), 6)

def lamp_pos(k, r, stretch):
    a = math.radians(LAMPS[k])
    c_, s_ = cs(a)
    return a, round(r * RING * c_, 6), round(r * RING * s_ * stretch, 6)

def build(level):
    full = level == "full"
    C, G = CAVERN, GROUND
    n = len(LAMPS) if full else 4
    S, lights = [], [hemisphere("#6e7a88", "#1a140d", intensity=HEMI_I)]
    for k in range(n):
        a, x, z = lamp_pos(k, C["radius"], C["stretch"])
        S.append(box(f"lampe-corps-{k}", [x, 0.15, z], [0.26, 0.3, 0.26], "#18191b", roughness=0.4, metalness=0.6))
        S.append(box(f"lampe-lentille-{k}", [x, 0.33, z], [0.15, 0.05, 0.15], AMBER, roughness=0.2, emissive=4.0))
        c_, s_ = cs(a)
        lights.append(spot(f"lamp-{k}", [x, 0.3 - FY, z], [round(C["radius"] * c_, 6), 3.2 - FY, round(C["radius"] * s_ * C["stretch"], 6)],
                           angle=22, penumbra=0.85, color=AMBER, intensity=LAMP_I))
    ground_ = ground(tex("#a07c52", "dirt", tile_size=420, bump=1.6, roughness=0.96, anti_tiling=True),
                     size=C["radius"] * 1.55, relief=G["relief"], relief_scale=G["relief_scale"], variation=G["variation"], edge_fade=0.0,
                     flat_radius=2.6, seed=3, ao=0.5 if full else 0.25, glow=G["glow"],
                     rocks=rocks(70 if full else 25, 0.09, "#e0c9a8", min_radius=3.0, max_radius=C["radius"] * 0.9))
    return scene(lighting=lights, sky=sky_color("#14161a"), ground=ground_, solids=S, cavern=cavern(colors=SLATE, **C),
                 exposure=1.5, environment_intensity=0.6, params=params() if full else ())

def params():
    C, G = CAVERN, GROUND
    targets = [("cavern/radius", 1, 0), ("ground/size", 1.55, 0)]
    for k in range(len(LAMPS)):
        a = math.radians(LAMPS[k])
        co, sn = cs(a)
        st = C["stretch"]
        r6 = lambda v: round(v, 6)
        targets += [(f"lights/lamp-{k}/position/0", r6(RING * co), 0), (f"lights/lamp-{k}/position/2", r6(RING * sn * st), 0),
                    (f"lights/lamp-{k}/target/0", co, 0), (f"lights/lamp-{k}/target/2", r6(sn * st), 0)]
        for part in ("corps", "lentille"):
            targets += [(f"solids/lampe-{part}-{k}/position/0", r6(RING * co), 0), (f"solids/lampe-{part}-{k}/position/2", r6(RING * sn * st), 0)]
    return [
        param("cavern_radius", "Chamber radius", 5, 24, C["radius"], targets, group="Chamber", unit="r", tab="structure"),
        param("cavern_height", "Vault height", 3, 16, C["height"], ["cavern/height"], group="Chamber", unit="r", tab="structure"),
        param("cavern_cyl", "Shape: egg ↔ cylinder", 0, 1, C["cylinder"], ["cavern/cylinder"], group="Chamber", tab="structure"),
        param("cavern_belly", "Widest point (low ↔ high)", 0, 0.9, C["belly"], ["cavern/belly"], group="Chamber", tab="structure"),
        param("cavern_rough", "Wall roughness", 0, 3, C["roughness"], ["cavern/roughness"], group="Walls", unit="r", tab="structure"),
        param("cavern_scale", "Size of the relief", 0.4, 6, C["scale"], ["cavern/scale"], group="Walls", unit="r", tab="structure", advanced=True),
        param("cavern_ridge", "Sharp slabs", 0, 1, C["ridge"], ["cavern/ridge"], group="Walls", tab="structure", advanced=True),
        param("cavern_glow", "Ambient light of the setting", 0, 1.5, C["glow"], ["cavern/glow"], group="Light", tab="structure"),
        param("light_hemi", "Ambient light on the model", 0, 3, HEMI_I, ["lights/sky/intensity"], group="Light", tab="structure"),
        param("light_lamps", "Amber spotlights: intensity", 0, 8, LAMP_I, ["lights/lamp*/intensity"], group="Light", tab="structure"),
        param("ground_glow", "Ground: own light (mood)", 0, 1.5, G["glow"], ["ground/glow"], group="Ground"),
    ]

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    for level, name in (("full", "scene.json"), ("light", "scene.light.json")):
        (here / name).write_text(json.dumps(build(level), indent=1) + "\n")
        print(THEME, level, "->", name)
    mn = scene(lighting=[hemisphere("#6e7a88", "#1a140d", intensity=HEMI_I)], sky=sky_color("#14161a"), ground=ground(tex("#a07c52", roughness=0.95), size=16, seed=3),
               cavern=cavern(colors=SLATE, **{**CAVERN, "roughness": 0.4}), exposure=1.3, environment_intensity=0.2)
    (here / "scene.min.json").write_text(json.dumps(mn, indent=1) + "\n")
    print(THEME, "min -> scene.min.json")
