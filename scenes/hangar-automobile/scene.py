#!/usr/bin/env python3
"""Hangar automobile: a premium showroom hall. Polished concrete that mirrors the model, charcoal wainscot,
steel roof frame with track spots, a backlit wall. Architecture is boxy, so boxes are right; the realism is
in the materials and the light."""
import sys; sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent.parent / "tools"))
from stagelib import *

THEME = "hangar-automobile"
P = palette(THEME)      # looked at: warm greys, near-black accents, bright white ceilings

WALL, CHARCOAL, STEEL, FLOOR = "#e6e2d9", "#2b2d31", "#575a61", "#a3a09a"
H, CEIL = 10.0, 7.5     # designed on a 1.0 grid, then scaled into model radii. A model is about one radius
KH, KV = 0.9, 0.42      # long: a real showroom is ~3 car lengths high (KV) but wide enough (KH) for the camera inside
FY = 0.45               # the floor lies about this far under the model's centre (for lights, placed from the centre)

def _p(v):
    return [v[0] * KH, v[1] * KV, v[2] * KH]
def _s(v):
    return [v[0] * (KH if v[0] > 6 else KV), v[1] * KV, v[2] * (KH if v[2] > 6 else KV)]
_box, _cyl, _solid = box, cylinder, solid
box = lambda id, pos, size, color, **kw: _box(id, _p(pos), _s(size), color, **kw)
cylinder = lambda id, pos, size, color, **kw: _cyl(id, _p(pos), _s(size), color, **kw)

S = []
# --- ceiling and roof frame -----------------------------------------------------------------------
S.append(box("ceiling", [0, CEIL + 0.2, 0], [2 * H + 2, 0.4, 2 * H + 2], "#202226", roughness=0.9))
for i, x in enumerate([-8, -5, -2, 1, 4, 7, 10 - 0.01]):
    x = min(x, H - 0.4)
    S.append(box(f"rafter-{i}", [x, CEIL - 0.45, 0], [0.18, 0.9, 2 * H], STEEL, roughness=0.42, metalness=0.75))
    S.append(box(f"rafter-flange-{i}", [x, CEIL - 0.92, 0], [0.5, 0.06, 2 * H], STEEL, roughness=0.42, metalness=0.75))
for i, z in enumerate([-7.5, -2.5, 2.5, 7.5]):
    S.append(box(f"purlin-{i}", [0, CEIL - 0.75, z], [2 * H, 0.22, 0.22], "#3a3d43", roughness=0.45, metalness=0.7))
# ventilation duct and cable trays
S.append(cylinder("duct", [0, CEIL - 1.35, -H + 2.2], [0.9, 2 * H, 0.9], "#9aa0a6", roughness=0.35, metalness=0.8, aim_at=[1, CEIL - 1.35, -H + 2.2]))
S.append(box("tray", [H - 1.6, CEIL - 1.2, 0], [0.5, 0.08, 2 * H], "#55585e", roughness=0.5, metalness=0.7))

# --- lighting fixtures: linear LED bars and track spots with visible lamps ---------------------------
for i, x in enumerate([-7, -3.5, 0, 3.5, 7]):
    for j, z in enumerate([-6, 0, 6]):
        S.append(box(f"led-{i}-{j}", [x, CEIL - 1.0, z], [0.28, 0.06, 4.2], "#fff6e6", roughness=0.3, emissive=4.0))
spots = [
    ("key", [-3.4, 3.8], dict(angle=26, penumbra=0.6, color="#fff1de", intensity=11.0, shadow=True)),
    ("rim", [3.6, -3.8], dict(angle=28, penumbra=0.7, color="#c8dcff", intensity=6.5)),
    ("fill", [4.4, 3.2], dict(angle=40, penumbra=0.9, color="#f0f3ff", intensity=2.6)),
    ("top", [0.0, 0.2], dict(angle=24, penumbra=0.8, color="#ffffff", intensity=3.6)),
]
lights = []
HANG = (CEIL - 1.5) * KV            # lamp height above the floor, radii
for sid, (x, z), kw in spots:
    x, z = x * KV, z * KV             # spots hang close above the model
    top = CEIL * KV
    lights.append(spot(sid, [x, HANG - FY, z], [0, 0.0, 0], **kw))
    d = (-x, -(HANG - FY), -z)
    L = (d[0] ** 2 + d[1] ** 2 + d[2] ** 2) ** 0.5
    u = [c / L for c in d]
    at = lambda t: [x + u[0] * t, HANG - FY + u[1] * t, z + u[2] * t]
    aim = at(3.0)
    S.append(_solid(f"{sid}-rod", "cylinder", [x, (HANG + top) / 2, z], [0.02, top - HANG, 0.02], "#222428", roughness=0.5, metalness=0.6, on_ground=True))
    S.append(_solid(f"{sid}-can", "cylinder", at(0.09), [0.11, 0.22, 0.11], "#1a1b1e", roughness=0.4, metalness=0.7, aim_at=aim, on_ground=False))
    S.append(_solid(f"{sid}-lens", "cylinder", at(0.2), [0.09, 0.02, 0.09], kw["color"], roughness=0.2, emissive=5.0, aim_at=aim, on_ground=False))

# --- columns: steel H-sections with base plates ------------------------------------------------------
for i, z in enumerate([-7.5, -2.5, 2.5, 7.5]):
    for sx in (-1, 1):
        x = sx * (H - 0.45)
        S.append(box(f"col-web-{sx}-{i}", [x, CEIL / 2, z], [0.12, CEIL, 0.55], CHARCOAL, roughness=0.5, metalness=0.55))
        S.append(box(f"col-fl-{sx}-{i}", [x, CEIL / 2, z - 0.24], [0.5, CEIL, 0.07], CHARCOAL, roughness=0.5, metalness=0.55))
        S.append(box(f"col-fr-{sx}-{i}", [x, CEIL / 2, z + 0.24], [0.5, CEIL, 0.07], CHARCOAL, roughness=0.5, metalness=0.55))
        S.append(box(f"col-base-{sx}-{i}", [x, 0.06, z], [0.9, 0.12, 0.9], "#7c7f85", roughness=0.4, metalness=0.7))

# --- wainscot, backlit wall, roller doors --------------------------------------------------------------
for name, pos, size in (("back", [0, 0.8, -H + 0.06], [2 * H, 1.6, 0.1]), ("front", [0, 0.8, H - 0.06], [2 * H, 1.6, 0.1]),
                        ("left", [-H + 0.06, 0.8, 0], [0.1, 1.6, 2 * H]), ("right", [H - 0.06, 0.8, 0], [0.1, 1.6, 2 * H])):
    S.append(box(f"wainscot-{name}", pos, size, CHARCOAL, roughness=0.55))
# backlit feature wall (diffuse white light box in a dark frame)
S.append(box("lightwall-frame", [0, 3.6, -H + 0.09], [11.2, 4.6, 0.12], "#15161a", roughness=0.5))
S.append(box("lightwall", [0, 3.6, -H + 0.16], [10.6, 4.0, 0.06], "#f6f1e8", roughness=0.6, emissive=0.55))
for i, x in enumerate([-8.2, 8.2]):
    S.append(box(f"door-{i}", [x, 2.1, -H + 0.1], [3.4, 4.2, 0.14], "#8d9298", roughness=0.4, metalness=0.6))
    for k in range(10):
        S.append(box(f"door-{i}-rib{k}", [x, 0.25 + k * 0.42, -H + 0.19], [3.4, 0.04, 0.06], "#60666c", roughness=0.45, metalness=0.6))

wall_tex = tex(WALL, "concrete", tile_size=300, bump=0.3, roughness=0.75)
walls = [wall(f"wall-{s}", s, wall_tex, width=(2 * H + 1) * KH, height=CEIL * KV, distance=H * KH) for s in ("back", "front", "left", "right")]

state = scene(
    lighting=[
        ambient(0.55, color="#f2eee6"),
        hemisphere("#f4f1ea", "#8d8a82", intensity=0.6),
        area("wall-glow", [0, 3.2 * KV - FY, (-H + 1.2) * KH], [0, 0.1, 0], width=10 * KH, height=4 * KV, color="#fff4e4", intensity=1.6),
    ] + lights,
    sky=sky_color("#111215"),
    ground=ground(
        tex(FLOOR, "concrete", tile_size=260, bump=0.15, roughness=0.14),
        size=(H + 0.6) * KH, shape="square", reflection=0.5, reflection_blur=1.1),
    walls=walls,
    solids=S,
    exposure=1.0,
    environment_intensity=0.35,
)
write(THEME, state)
