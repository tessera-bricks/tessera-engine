#!/usr/bin/env python3
"""A race circuit in the countryside: realistic, open, with a generated layout.

Family: open, realistic. Budget: full ~2200 solids / ~250 paint shapes, light ~1100 solids, min paint and a few solids; 8 lights.
Grass, road, gravel and concrete are procedural materials. Day or night: at night the sun goes off and four tall
floodlight masts light the track.
The layout is drawn from SEED: a main straight along +Z, then a loop through random points on its +X side, rejected while it
crosses itself or turns too tight. The model can stand at three places (finish line, a corner, the pits).
Units are model radii (a car is about 3 long): 1 is about 2.7 m. An angle is in degrees: 0 toward +Z, 90 toward +X.
"""
import json
import math
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from stagelib import *  # noqa: E402,F403

THEME = "racetrack"

# --- layout -------------------------------------------------------------------------------------
SEED = 11          # another number, another circuit
HALF = 48.0        # half the length of the main straight
REACH = 46.0       # how far the loop goes from the straight
BENDS = 6          # random points of the loop: more = twistier
JITTER = 0.55      # 0 = a plain oval, 0.7 = very uneven
WIDTH = 5.0        # track width
STEP = 0.8         # sampling of the centre line
TIGHT = 24.0       # a turn of a smaller radius gets kerbs
MIN_RADIUS = 6.5   # tighter layouts are rejected
# --- pits (on the -X side of the main straight) ---------------------------------------------------
PIT_WALL_X = -5.0
PIT_LANE_X = -8.6
PIT_LANE_W = 3.6
GARAGE_X = -14.8   # front of the garages
GARAGE_W = 6.0
GARAGES = 9
# --- look ---------------------------------------------------------------------------------------
SUN_AZ, SUN_EL = 48, 36
HEMI_I, SUN_I = 0.95, 3.2
PODIUM_X, PODIUM_Z, PODIUM_STEP = -15.0, -37.0, 0.55
FLAG_DIAMOND, FLAG_WAVE = 0.35, 0.6
MOON_I, PODIUM_SHARE = 0.9, 0.22
LINE_Z = -4.2      # the finish line, just behind the model
FLOOD_I = 2.6      # a floodlight at night (the light it throws where it aims)
HILLS, HILL_LENGTH = 1.3, 70.0   # soft hills: height and distance between them (the pits stay level)
WALL_TONE, BARRIER = "#b8b5ad", "#c4c1b9"
MAP = 230.0
GRASS, GRASS_STRIPE, ASPHALT, PIT_ASPHALT = "#5d7a32", "#647f35", "#5c5e62", "#6b6d6f"
CONCRETE, GRAVEL = "#8d8a83", "#a8946c"
WHITE, RED, YELLOW, GREEN, BLUE, RUBBER = "#d9d9d4", "#a81d1a", "#d5a514", "#1d6b4a", "#1c2c5c", "#222326"
SKID = "#35373b"


# --- centre line -----------------------------------------------------------------------------------
def catmull(p, per=24):
    """A closed Catmull-Rom curve through the points."""
    out, n = [], len(p)
    for i in range(n):
        a, b, c_, d = p[i - 1], p[i], p[(i + 1) % n], p[(i + 2) % n]
        for k in range(per):
            t = k / per
            out.append(tuple(0.5 * (2 * b[j] + (-a[j] + c_[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c_[j] - d[j]) * t * t
                                    + (-a[j] + 3 * b[j] - 3 * c_[j] + d[j]) * t ** 3) for j in (0, 1)))
    return out


def resample(pts, step):
    length = [0.0]
    for i in range(len(pts)):
        length.append(length[-1] + math.dist(pts[i], pts[(i + 1) % len(pts)]))
    n = round(length[-1] / step)
    out, k = [], 0
    for i in range(n):
        s = i * length[-1] / n
        while length[k + 1] < s:
            k += 1
        a, b = pts[k], pts[(k + 1) % len(pts)]
        t = (s - length[k]) / (length[k + 1] - length[k])
        out.append((a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t))
    return out


class Track:
    def __init__(self, pts):
        self.p, n = pts, len(pts)
        self.n = n
        self.heading = [math.atan2(pts[(i + 1) % n][0] - pts[i - 1][0], pts[(i + 1) % n][1] - pts[i - 1][1]) for i in range(n)]
        # signed curvature (positive: turning toward +angle), smoothed
        raw = [math.remainder(self.heading[(i + 1) % n] - self.heading[i - 1], math.tau) / (2 * STEP) for i in range(n)]
        self.curve = [sum(raw[(i + k) % n] for k in range(-3, 4)) / 7 for i in range(n)]

    def side(self, i, off):
        """The point `off` to the side of sample i (positive: toward growing angles, the right of travel seen from above)."""
        i %= self.n
        h = self.heading[i]
        return (self.p[i][0] + math.cos(h) * off, self.p[i][1] - math.sin(h) * off)

    def line(self, a, b, off):
        return [self.side(i, off) for i in range(a, b + 1)]

    def clear_of(self, q, margin):
        return all(math.dist(q, p) >= margin for p in self.p)


def layout(seed):
    rnd = random.Random(seed)
    for _ in range(4000):
        pts = [(0, -HALF), (0, -HALF / 2), (0, 0), (0, HALF / 2), (0, HALF), (REACH * 0.28, HALF + 19)]
        for k in range(1, BENDS + 1):
            a = math.pi * k / (BENDS + 1)
            wob = 1 + rnd.uniform(-JITTER, JITTER)
            pts.append((max(9.0, REACH * math.sin(a) * wob + 6), (HALF + 8) * math.cos(a) + rnd.uniform(-7, 7)))
        pts.append((REACH * 0.28, -HALF - 19))
        t = Track(resample(catmull(pts), STEP))
        if max(abs(k) for k in t.curve) > 1 / MIN_RADIUS or min(x for x, z in t.p) < -1.5:
            continue
        near = int(WIDTH * 3.4 / STEP)
        if all(math.dist(t.p[i], t.p[j]) > WIDTH * 2.6 for i in range(0, t.n, 3) for j in range(i + near, t.n, 3) if t.n - (j - i) > near):
            return t
    raise SystemExit("no layout for this seed: change SEED, BENDS or JITTER")


def corners(t):
    """The runs of samples that turn tighter than TIGHT, widened a little: (first, last, apex)."""
    tight = [abs(k) > 1 / TIGHT for k in t.curve]
    start = next(i for i in range(t.n) if not tight[i])
    out, i = [], start
    while i < start + t.n:
        if tight[i % t.n]:
            j = i
            while tight[(j + 1) % t.n] and (t.curve[(j + 1) % t.n] > 0) == (t.curve[i % t.n] > 0):
                j += 1
            if j - i >= 6:
                out.append((i - 4, j + 4, max(range(i, j + 1), key=lambda k: abs(t.curve[k % t.n]))))
            i = j + 1
        else:
            i += 1
    return out


def in_pits(x, z, margin=0.0):
    return -26 - margin < x < -2.6 + margin and abs(z) < HALF - 6 + margin


# --- build ----------------------------------------------------------------------------------------
def build(level):
    full, small = level == "full", level == "min"
    t = layout(SEED)
    turns = corners(t)
    rnd = random.Random(SEED + 1)
    P, S = [], []
    asphalt = None if small else material("asphalt", wear=0.45, cracks=0.08, stains=0.15)

    def mark(id, shape, color, layer, **kw):
        P.append(paint(f"{id}-{len(P)}", shape, color, layer=layer, **kw))

    def bar(id, a, b, y, thick, high, color, **kw):
        """A box from a to b (ground points): its length along the line, standing `high`."""
        mx, mz = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
        d = math.dist(a, b)
        if d > 0.05:
            S.append(box(f"{id}-{len(S)}", [mx, y, mz], [thick, d, high], color, aim_at=[b[0], y, b[1]], **kw))

    def block(id, x, y, z, sx, sy, sz, color, **kw):
        """A box sx wide, sy high, sz long along Z, that turns with the setting."""
        S.append(box(f"{id}-{len(S)}", [x, y, z], [sx, sz, sy], color, aim_at=[x, y, z + 1], **kw))

    def post(id, x, y, z, d, high, color, **kw):
        S.append(cylinder(f"{id}-{len(S)}", [x, y, z], [d, high, d], color, **kw))

    conc = None if small else material(wear=0.35, stains=0.12, cracks=0.08)
    panel = None if small else material(wear=0.35, joints=1.6, stains=0.15, cracks=0.1)

    def links(points, joined):
        linked = joined or [True] * (len(points) - 1)
        ends = [q for k, q in enumerate(points) if (k < len(linked) and linked[k]) or (k > 0 and linked[k - 1])]
        return ends, [(points[k], points[k + 1]) for k, on in enumerate(linked) if on]

    def guardrail(id, points, joined=None):
        """A steel crash barrier: short posts, and two corrugated beams from post to post, dull galvanised metal."""
        ends, spans = links(points, joined)
        for q in ends:
            post(f"{id}-post", q[0], 0.24, q[1], 0.1, 0.48, "#4c5054", roughness=0.8, metalness=0.2)
        for a, b in spans:
            for y in (0.19, 0.39):
                bar(f"{id}-web", a, b, y, 0.11, 0.15, "#777d82", roughness=0.75, metalness=0.25)
                for edge in (-0.055, 0.055):
                    bar(f"{id}-rib", a, b, y + edge, 0.17, 0.045, "#8c9297", roughness=0.7, metalness=0.25)

    def catch_fence(id, points, high):
        """Dark posts and thin cables above a wall, to stop what flies."""
        ends, spans = links(points, None)
        for q in ends:
            post(f"{id}-post", q[0], high / 2, q[1], 0.09, high, "#45494d", roughness=0.7, metalness=0.3)
        for a, b in spans:
            for share in (0.6, 0.74, 0.87, 0.99):
                bar(f"{id}-cable", a, b, high * share, 0.03, 0.03, "#5b6064", roughness=0.7, metalness=0.3)

    # gravel traps and painted run-off outside the corners
    for n, (a, b, apex) in enumerate(turns):
        out = -1 if t.curve[apex % t.n] > 0 else 1
        mark("trap", p_line(t.line(a - 3, b + 6, out * (WIDTH / 2 + 4.2)), 4.6), GRAVEL, 1, roughness=1.0, material=None if small else material("asphalt", wear=0.2))
        mark("runoff", p_line(t.line(a, b + 4, out * (WIDTH / 2 + 1.35)), 1.1), (GREEN, BLUE)[n % 2], 2, wear=0.35)

    # the road, the pit lane and its ways in and out, the paddock
    loop = t.p + t.p[:2]
    mark("track", p_line(loop, WIDTH), ASPHALT, 3, roughness=0.72, material=asphalt)
    pit_way = [(-1.6, -HALF + 1), (-3.6, -HALF + 6), (PIT_LANE_X, -HALF + 15), (PIT_LANE_X, HALF - 15), (-3.6, HALF - 6), (-1.6, HALF - 1)]
    mark("pit-lane", p_line(pit_way, PIT_LANE_W), PIT_ASPHALT, 2, roughness=0.7, material=asphalt)
    mark("paddock", p_rect(((GARAGE_X - 5.2 + PIT_LANE_X - PIT_LANE_W / 2) / 2, 0), (PIT_LANE_X - PIT_LANE_W / 2 - GARAGE_X + 5.3, GARAGES * GARAGE_W)),
         CONCRETE, 3, roughness=0.85, material=None if small else material(wear=0.5, joints=3.0, stains=0.5, cracks=0.1))

    # edge lines
    for off in (-(WIDTH / 2 - 0.3), WIDTH / 2 - 0.3):
        mark("edge", p_line(t.line(0, t.n, off), 0.16), WHITE, 4, wear=0.2)
    for off in (-PIT_LANE_W / 2 + 0.2, PIT_LANE_W / 2 - 0.2):
        mark("pit-edge", p_line([(x + off, z) for x, z in pit_way[2:4]], 0.13), WHITE, 4, wear=0.25)

    # kerbs: white, with red blocks, on both sides of every corner
    for a, b, apex in turns:
        for off in (-(WIDTH / 2 + 0.22), WIDTH / 2 + 0.22):
            line = t.line(a, b, off)
            mark("kerb", p_line(line, 0.62), WHITE, 5, wear=0.15)
            mark("kerb-red", p_line(line, 0.62, dash=(0.8, 0.8)), RED, 6, wear=0.2)

    # finish line, start grid, pit boxes
    at_line = min(range(t.n), key=lambda i: math.dist(t.p[i], (0.0, LINE_Z)))

    def on_grid(off, forward):
        """The point `off` to the side of the road, `forward` along it from the finish line: it follows the bends."""
        k = at_line + forward / STEP
        a, b = t.side(math.floor(k), off), t.side(math.floor(k) + 1, off)
        f = k - math.floor(k)
        return (a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f)

    cell = (WIDTH - 0.6) / 9
    for i in range(10):
        for j in range(3):
            off = -WIDTH / 2 + 0.3 + i * cell
            mark("check", p_line([on_grid(off, j * 0.45 - 0.225), on_grid(off, j * 0.45 + 0.225)], cell), WHITE if (i + j) % 2 else RUBBER, 6)
    for k in range(10):
        off, back = (-1.15 if k % 2 == 0 else 1.15), -2.2 - k * 3.4
        mark("grid", p_line([on_grid(off - 0.85, back - 0.9), on_grid(off - 0.85, back), on_grid(off + 0.85, back), on_grid(off + 0.85, back - 0.9)], 0.11), WHITE, 6, wear=0.2)
    for k in range(GARAGES):
        z = (k - (GARAGES - 1) / 2) * GARAGE_W
        x0, x1 = GARAGE_X + 0.25, PIT_LANE_X - 0.2
        mark("box", p_line([(x0, z - 2.2), (x1, z - 2.2), (x1, z + 2.2), (x0, z + 2.2)], 0.14), YELLOW, 6, wear=0.3)
        mark("box-stop", p_rect(((x0 + x1) / 2, z + 1.7), (1.8, 0.16)), WHITE, 6, wear=0.3)
    mark("pit-entry-hatch", p_zebra((-3.9, -HALF + 13), (1.4, 8), 0.3, 0.55, slant=55), WHITE, 6, wear=0.3)

    # rubber left by the tyres
    if not small:
        for a, b, apex in turns:
            for _ in range(9 if full else 4):
                i = rnd.randint(a - 12, b)
                j = i + rnd.randint(8, 24)
                start, end = rnd.uniform(-1.5, 1.5), rnd.uniform(-1.9, 1.9)
                line = [t.side(k, start + (end - start) * (k - i) / (j - i)) for k in range(i, j + 1)]
                for d in (-0.32, 0.32):
                    mark("skid", p_line([(x + d * 0.7, z + d * 0.7) for x, z in line], 0.075), SKID, 7, wear=0.7, roughness=0.6)
        for k in range(8 if full else 4):
            off, back = (-1.15 if k % 2 == 0 else 1.15), -2.2 - k * 3.4
            for d in (-0.45, 0.45):
                ahead = 0.9 + rnd.uniform(0, 1.0)
                mark("launch", p_line([on_grid(off + d, back - 0.6), on_grid(off + d, back), on_grid(off + d, back + ahead)], 0.11), RUBBER, 7, wear=1.0)

    # the barriers round the track: one line each side, further out behind the gravel; open where the track or the pits are
    for side in (-1, 1):
        wide = [7.2 if any((i - a + 7) % t.n <= b - a + 19 and (-1 if t.curve[apex % t.n] > 0 else 1) == side for a, b, apex in turns) else 3.4 for i in range(t.n)]
        margin = [sum(wide[(i + k) % t.n] for k in range(-9, 10)) / 19 for i in range(t.n)]
        m = round(t.n / 5)
        at = [round(k * t.n / m) for k in range(m + 1)]
        pts = [t.side(i, side * (WIDTH / 2 + margin[i % t.n])) for i in at]

        def free(q):
            return t.clear_of(q, WIDTH / 2 + 2.0) and not in_pits(*q)

        joined = [free(a_) and free(b_) and free(((a_[0] + b_[0]) / 2, (a_[1] + b_[1]) / 2)) and math.dist(a_, b_) < 14 for a_, b_ in zip(pts, pts[1:])]
        guardrail("barrier", pts, joined)

    # tyre walls at the outside of the corners
    if not small:
        for a, b, apex in turns:
            out = -1 if t.curve[apex % t.n] > 0 else 1
            for k in range(-6, 13, 2 if full else 3):
                q = t.side(apex + k, out * (WIDTH / 2 + 6.6))
                if t.clear_of(q, WIDTH / 2 + 1.5) and not in_pits(*q):
                    post("tyres", q[0], 0.36, q[1], 0.95, 0.72, "#17181a", roughness=0.95)
                    post("tyres-band", q[0], 0.62, q[1], 0.97, 0.1, (RED, WHITE)[k % 2], roughness=0.8)

    def rod(id, a, b, d, color, **kw):
        """A round bar between two points in space (roof edges, rails, trusses)."""
        S.append(cylinder(f"{id}-{len(S)}", [(a[i] + b[i]) / 2 for i in range(3)], [d, math.dist(a, b), d], color, aim_at=list(b), **kw))

    def slab(id, a, b, z, length, thick, color, **kw):
        """A plate from a = (x, y) to b = (x, y), `length` long along Z: a sloped roof."""
        mx, my = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
        S.append(box(f"{id}-{len(S)}", [mx, my, z], [length, math.dist(a, b), thick], color, aim_at=[b[0], b[1], z], **kw))

    # pit wall: concrete panels on a foot, a painted band, the posts and cables of the fence
    for k in range(int((2 * HALF - 34) / 4)):
        z = -HALF + 19 + k * 4
        block("pit-wall-foot", PIT_WALL_X, 0.1, z, 0.62, 0.2, 3.96, BARRIER, material=conc)
        block("pit-wall", PIT_WALL_X, 0.48, z, 0.36, 0.6, 3.9, BARRIER, material=conc)
        if not small:
            block("pit-wall-band", PIT_WALL_X, 0.62, z, 0.39, 0.12, 3.9, RED if k % 2 else WHITE)

    if not small:
        ends = int((2 * HALF - 34) / 4)
        catch_fence("pit-fence", [(PIT_WALL_X, -HALF + 17 + k * 4) for k in range(ends + 1)], 1.9)

    # the pit building: garages under a balcony, a glazed floor with mullions, a roof with its equipment
    length = GARAGES * GARAGE_W
    deep, back, front = 5.0, GARAGE_X - 5.0, GARAGE_X
    mid = front - deep / 2
    block("pit-back", back, 1.55, 0, 0.3, 3.1, length, WALL_TONE, material=panel)
    block("pit-ceiling", mid, 3.0, 0, deep, 0.16, length, "#8f8c86", material=conc)
    block("pit-balcony", front - 0.1, 3.22, 0, 2.2, 0.28, length + 0.8, WALL_TONE, material=conc)
    rod("pit-balcony-edge", (front + 1.0, 3.22, -length / 2 - 0.4), (front + 1.0, 3.22, length / 2 + 0.4), 0.28, "#d8d5ce", material=conc)
    block("pit-upper", mid - 0.5, 4.45, 0, deep - 1.4, 2.2, length, WALL_TONE, material=panel)
    S.append(box("window-band", [front - 1.14, 4.5, 0], [0.1, length - 0.8, 1.45], "#26404f", roughness=0.08, metalness=0.8, emissive=0.0, aim_at=[front - 1.14, 4.5, 1]))
    for k in range(int(length / 2.0) + 1):
        block("pit-mullion", front - 1.06, 4.5, -length / 2 + 0.4 + k * (length - 0.8) / int(length / 2.0), 0.1, 1.55, 0.09, "#c9cbcd", metalness=0.6, roughness=0.35)
    block("pit-sill", front - 1.02, 3.72, 0, 0.22, 0.1, length, "#8c8f92", metalness=0.4)
    block("pit-parapet", front - 1.2, 5.72, 0, 0.3, 0.34, length + 0.4, WALL_TONE, material=conc)
    block("pit-roof", mid - 0.4, 5.6, 0, deep - 0.6, 0.16, length + 0.3, "#55585c", material=conc)
    block("pit-canopy", front - 0.2, 5.95, 0, 3.0, 0.14, length + 1.2, "#d9dbdd", metalness=0.4, roughness=0.35)
    rod("pit-canopy-edge", (front + 1.3, 5.95, -length / 2 - 0.6), (front + 1.3, 5.95, length / 2 + 0.6), 0.2, "#b0261f", roughness=0.4)
    if not small:
        for k in range(int(length / 2.2) + 1):
            z = -length / 2 + k * 2.2
            post("rail-stanchion", front + 0.95, 3.75, z, 0.06, 0.8, "#aeb2b5", metalness=0.8, roughness=0.3)
        for y in (3.75, 4.15):
            rod("balcony-rail", (front + 0.95, y, -length / 2), (front + 0.95, y, length / 2), 0.06, "#c4c7ca", metalness=0.8, roughness=0.3)
        for k in range(8):
            z = -length / 2 + 3 + k * (length - 6) / 7
            block("roof-unit", mid - 1.0 + (k % 2) * 0.6, 6.05, z, 1.3, 0.75, 1.9, "#a8abae", metalness=0.5, roughness=0.45)
            post("roof-vent", mid + 0.3, 6.0, z + 2.0, 0.45, 0.65, "#7e8286", metalness=0.6)
    teams = [RED, "#1f3f8f", "#d8d8d8", "#127a54", "#c96a12", "#222428", YELLOW, "#7a1f6a", "#2a86a8"]
    for k in range(GARAGES + 1):
        z = (k - GARAGES / 2) * GARAGE_W
        block("pit-pillar", mid, 1.54, z, deep, 3.08, 0.3, WALL_TONE, material=conc)
        post("pit-column", front + 0.05, 1.54, z, 0.55, 3.08, WALL_TONE, material=conc)
        post("downpipe", front - 1.0, 4.4, z, 0.14, 2.3, "#6c7074", metalness=0.7)
        if k < GARAGES:
            zc = z + GARAGE_W / 2
            # a light panel: a dark case, the team's colour lit from inside, its number in white dots
            block("panel-case", front + 0.26, 2.72, zc, 0.16, 0.66, GARAGE_W - 0.7, "#17191d", metalness=0.5, roughness=0.4)
            S.append(box(f"sign-{k}", [front + 0.36, 2.72, zc], [0.05, GARAGE_W - 0.95, 0.48], teams[k % len(teams)], emissive=0.5, aim_at=[front + 0.36, 2.72, zc + 1]))
            for j in range(k % 3 + 1):
                S.append(box(f"sign-mark-{len(S)}", [front + 0.395, 2.72, zc - 1.6 + j * 0.34], [0.03, 0.18, 0.3], "#f4f6fa", emissive=0.9, aim_at=[front + 0.395, 2.72, zc - 0.6 + j * 0.34]))
            S.append(box(f"lamp-garage-{k}", [mid + 0.5, 2.9, zc], [0.5, GARAGE_W - 2.0, 0.07], "#f4f3ea", emissive=0.1, aim_at=[mid + 0.5, 2.9, zc + 1]))
            # the roll-up door, half open
            for j in range(5 if full else 1):
                block("pit-door", front - 0.25, 2.36 - j * 0.14 if full else 2.1, zc, 0.07 + 0.03 * (j % 2), 0.13 if full else 0.65, GARAGE_W - 0.5, "#a3a7ab", metalness=0.7, roughness=0.4)
            if full:
                block("pit-bench", back + 0.6, 0.45, zc, 0.7, 0.9, 2.8, "#8a2420" if k % 2 else "#2b2f36", metalness=0.4, roughness=0.4)
                block("pit-bench-top", back + 0.6, 0.93, zc, 0.8, 0.07, 2.9, "#b9bcc0", metalness=0.8, roughness=0.3)
                block("pit-screen", back + 0.2, 1.75, zc - 0.8, 0.08, 0.6, 1.0, "#10151c", roughness=0.1, metalness=0.5)
                for j in (-1, 1):
                    for y in (0.2, 0.55, 0.9):
                        post("pit-tyre", back + 0.9, y, zc + j * 2.1, 0.82, 0.33, "#17181a", roughness=0.95)
                        post("pit-tyre-rim", back + 0.9, y, zc + j * 2.1, 0.4, 0.345, "#7c8084", metalness=0.8, roughness=0.35)
    # race control tower at the end of the pits
    zt = length / 2 + 4.5
    post("tower-shaft", mid, 4.3, zt, 3.0, 8.6, WALL_TONE, material=conc)
    post("tower-floor", mid, 8.8, zt, 5.4, 0.4, WALL_TONE, material=conc)
    S.append(cylinder("window-tower", [mid, 9.85, zt], [4.6, 1.7, 4.6], "#26404f", roughness=0.08, metalness=0.8, emissive=0.0))
    post("tower-roof", mid, 10.9, zt, 5.8, 0.4, "#d9dbdd", metalness=0.4, roughness=0.35)
    post("tower-mast", mid, 12.4, zt, 0.14, 2.8, "#8a8e93", metalness=0.7)

    # grandstands: concrete tiers with aisles, seats, a sloped roof on trusses
    seats = ["#b4302a", "#d8d5cd", "#2b4f86"]
    stands = []
    def grandstand(bloc, x0, zc, groups, tiers, roof):
        """A stand facing -X, its front at x0: `groups` of seats side by side, `tiers` high."""
        long = groups * 6.6
        centres = [(g - (groups - 1) / 2) * 6.6 for g in range(groups)]
        for k in range(tiers):
            x, h = x0 + k * 1.05, 0.9 + k * 0.56
            block("stand-step", x, h / 2, zc, 1.05, h, long - 0.2, WALL_TONE, material=conc)
            if small:
                continue
            for group, zs in enumerate(centres):
                if full:
                    for j in range(5):
                        z = zc + zs - 2.2 + j * 1.1
                        tone = seats[(bloc + (1 if (k + j + group) % 7 < 2 else 0)) % 3]
                        block("seat", x + 0.05, h + 0.11, z, 0.42, 0.1, 0.8, tone, roughness=0.55)
                        block("seat-back", x + 0.27, h + 0.36, z, 0.09, 0.42, 0.8, tone, roughness=0.55)
                else:
                    block("seat", x + 0.1, h + 0.2, zc + zs, 0.45, 0.3, 5.3, seats[bloc % 3])
            for zs in [c + 3.3 for c in centres[:-1]]:
                block("stand-aisle", x - 0.26, h + 0.14, zc + zs, 0.52, 0.28, 0.9, "#d2cfc6", material=conc)
        top = 0.9 + (tiers - 1) * 0.56
        rear = x0 + (tiers - 1) * 1.05 + 0.7
        half = long / 2
        block("stand-back", rear, (top + (3.0 if roof else 0.9)) / 2, zc, 0.3, top + (3.0 if roof else 0.9), long, WALL_TONE, material=panel)
        if roof:
            slab("stand-roof", (x0 - 0.6, 7.7), (rear + 0.6, top + 3.2), zc, long + 0.2, 0.16, "#d7d9db", metalness=0.45, roughness=0.35)
            rod("stand-roof-edge", (x0 - 0.6, 7.7, zc - half - 0.1), (x0 - 0.6, 7.7, zc + half + 0.1), 0.32, "#b0261f", roughness=0.4)
            spans = max(1, round(long / 9.7))
            for n in range(spans + 1):
                z = zc - half + 0.2 + n * (long - 0.4) / spans
                post("stand-column", rear - 0.2, (top + 3.0) / 2, z, 0.34, top + 3.0, "#6b7075", metalness=0.7)
                rod("stand-truss", (rear - 0.2, top + 1.6, z), (x0 + 1.2, 7.25, z), 0.16, "#6b7075", metalness=0.7)
        for z in (zc - half, zc + half):
            rod("stand-hand", (x0 - 0.4, 1.9, z), (rear, top + (1.2 if roof else 0.9), z), 0.08, "#c4c7ca", metalness=0.8)
        block("stand-front", x0 - 0.8, 0.55, zc, 0.22, 1.1, long, BARRIER, material=conc)
        if not small:
            posts = round(long / 4)
            catch_fence("stand-fence", [(x0 - 0.8, zc - half + n * long / posts) for n in range(posts + 1)], 1.65)

    # two long roofed stands along the main straight
    for bloc, zc in enumerate((-17.3, 17.3)):
        x0 = 11.0
        if not t.clear_of((x0 + 6, zc - 15), WIDTH + 6) or not t.clear_of((x0 + 6, zc + 15), WIDTH + 6):
            continue
        stands.append(zc)
        grandstand(bloc, x0, zc, 5, 7, True)

    # and a small open one behind the barrier of the corner furthest from the pits, facing the road
    pads = []
    for a, b, apex in sorted(turns, key=lambda c_: -math.hypot(*t.p[c_[2] % t.n])):
        out = -1 if t.curve[apex % t.n] > 0 else 1
        px, pz = t.side(apex, out * (WIDTH / 2 + 9.0))
        nx, nz = t.side(apex, out)[0] - t.p[apex % t.n][0], t.side(apex, out)[1] - t.p[apex % t.n][1]

        def turned(x, z, px=px, pz=pz, nx=nx, nz=nz):
            return px + nx * x - nz * z, pz + nz * x + nx * z

        foot = [turned(x, z) for x in (-1.0, 2.5, 6.0) for z in (-7.0, 0.0, 7.0)]
        if not all(t.clear_of(q, WIDTH / 2 + 7.0) and not in_pits(*q, 4) for q in foot):
            continue
        first = len(S)
        grandstand(1, 0.0, 0.0, 2, 5, False)
        for s in S[first:]:
            for point in (s["position"], s["aim_at"]):
                if point:
                    point[0], point[2] = turned(point[0], point[2])
        pads.append((*turned(2.5, 0.0), 9.0))
        break

    # start gantry, with the lights of a grand prix start: five dark pods hung against its beam, each a column of two
    # lenses, seen from the grid and from the other side. The red ones lie over dull ones and are shown column by column
    gz = LINE_Z - 0.6
    for x in (-WIDTH / 2 - 1.9, WIDTH / 2 + 1.9):
        post("gantry-post", x, 1.75, gz, 0.2, 3.5, "#3c3f43", metalness=0.7, roughness=0.4)
    bar("gantry-beam", (-WIDTH / 2 - 2.0, gz), (WIDTH / 2 + 2.0, gz), 3.4, 0.22, 0.2, "#2a2d31", roughness=0.6)
    for k in range(5):
        x = (k - 2) * 0.72
        block("start-pod", x, 2.94, gz, 0.46, 0.74, 0.24, "#0c0d0f", roughness=0.7)
        for y in (3.12, 2.77):
            for side in (-1, 1):
                S.append(cylinder(f"start-lamp-{len(S)}", [x, y, gz + side * 0.125], [0.27, 0.04, 0.27], "#2a0d0b", roughness=0.4, aim_at=[x, y, gz + side]))
                S.append(cylinder(f"start-red{k}-{len(S)}", [x, y, gz + side * 0.15], [0.275, 0.03, 0.275], "#d40000", emissive=0.75, roughness=0.4,
                                  aim_at=[x, y, gz + side]))

    # marshals' posts and braking boards before the corners
    for a, b, apex in turns:
        out = -1 if t.curve[apex % t.n] > 0 else 1
        for d, boards in ((13, 1), (25, 2), (37, 3)):
            q = t.side(a - d, out * (WIDTH / 2 + 2.2))
            if not t.clear_of(q, WIDTH / 2 + 1.0) or in_pits(*q) or abs(t.curve[(a - d) % t.n]) > 1 / TIGHT:
                continue
            post("board-post", q[0], 0.35, q[1], 0.08, 0.7, "#2c2e31")
            q2 = t.side(a - d, out * (WIDTH / 2 + 2.2 + 0.9))
            bar("board", q, q2, 1.0, 0.08, 0.7, WHITE)
            for k in range(boards):
                u = (k + 1) / (boards + 1)
                m, m2 = (tuple(q[i] + (q2[i] - q[i]) * u for i in (0, 1)), tuple(q[i] + (q2[i] - q[i]) * (u + 0.09) for i in (0, 1)))
                bar("board-mark", m, m2, 1.0, 0.11, 0.55, RUBBER)

    # floodlights: four tall masts, one wide soft light each
    # the podium, at the pit entry, before the pit wall begins: it faces the track, so the grandstands see it. The model on
    # the first step, the backdrop behind it (chosen by `podium_backdrop`: the chequered flag, or the sponsors' wall). Seen
    # from the front, the second step is on the left and the third on the right
    px, pz, step = PODIUM_X, PODIUM_Z, PODIUM_STEP
    front = px + 1.3
    mark("podium-apron", p_rect((px, pz), (9.0, 13.0)), PIT_ASPHALT, 3, roughness=0.75, material=asphalt)
    block("podium-carpet", front + 1.0, 0.012, pz, 1.8, 0.02, 6.4, "#7d1018", roughness=0.95)
    digits = {1: [(0.0, 0.02, 0.34, 0.07), (0.13, -0.05, 0.07, 0.09)],
              2: [(0.14, 0.0, 0.06, 0.24), (0.07, 0.09, 0.14, 0.06), (0.0, 0.0, 0.06, 0.24), (-0.07, -0.09, 0.14, 0.06), (-0.14, 0.0, 0.06, 0.24)],
              3: [(0.14, 0.0, 0.06, 0.24), (0.0, 0.0, 0.06, 0.24), (-0.14, 0.0, 0.06, 0.24), (0.0, 0.09, 0.34, 0.06)]}
    for place, z, wide, high in ((1, pz, 2.0, step), (2, pz + 1.86, 1.7, step * 0.7), (3, pz - 1.86, 1.7, step * 0.48)):
        metal = {1: "#d4a62a", 2: "#c9ced6", 3: "#a5632f"}[place]    # gold, silver, bronze
        # gloss black, the look of the platform: its top under a thin plate that, on the first step, mirrors the model
        block("podium-step", px, (high - 0.012) / 2, z, 2.6, high - 0.012, wide, "#17181c", roughness=0.35, metalness=0.6)
        block("podium-top", px, high - 0.006, z, 2.6, 0.012, wide, "#07080b", roughness=0.05, reflection=0.9 if place == 1 else 0.0)
        block("podium-edge", front + 0.012, high - 0.045, z, 0.03, 0.09, wide, metal, metalness=0.65, roughness=0.3)
        mid = (high - 0.09) / 2
        scale = min(1.0, (high - 0.08) / 0.36)
        for y, u, h, w in digits[place]:
            block("podium-digit", front + 0.015, mid + y * scale, z - u * scale, 0.02, h * scale, w * scale, metal, metalness=0.55, roughness=0.3)

    back = px - 1.9
    wide, high = 9.0, 3.6
    for z in (-wide / 2 - 0.08, wide / 2 + 0.08):
        block("backdrop-post", back - 0.08, high / 2 + 0.1, pz + z, 0.14, high + 0.2, 0.14, "#5a5e63", metalness=0.6, roughness=0.5)
    block("backdrop-wall", back - 0.08, high / 2, pz, 0.1, high, wide, "#111216", roughness=0.8)

    def face(id, z, y, w, h, color, depth=0.0, **kw):
        block(id, back - 0.02 + depth, y, pz + z, 0.015, h, w, color, roughness=0.75, **kw)

    cell = 0.45
    if not small:
        # the chequered flag, edge to edge: one panel, its pattern worked out by the renderer
        face("bd-flag-field", 0.0, high / 2, wide, high, "#e8eaee", material=material("checker", joints=cell, diamond=FLAG_DIAMOND, wave=FLAG_WAVE, contrast=1.0))
    # the sponsors' wall: dull panels over a dark blue, a chequered band above and below
    shown = len(S)
    face("bd-team", 0.0, high / 2, wide, high, "#16213f")
    for row, y in enumerate((0.95, 1.8, 2.65)):
        for k in range(5):
            z = -3.4 + k * 1.7 + (0.25 if row % 2 else -0.25)
            face("bd-team", z, y, 1.15, 0.42, ("#d8dbe0", "#b3121b", "#d9a321", "#1f7a58", "#d8dbe0")[(k + row) % 5], depth=0.015)
    if not small:
        for y in (0.11, 0.33, high - 0.33, high - 0.11):
            for i in range(round(wide / 0.22)):
                if (i + round(y / 0.22)) % 2 == 0:
                    face("bd-team", -wide / 2 + (i + 0.5) * wide / round(wide / 0.22), y, wide / round(wide / 0.22), 0.22, "#e8eaee", depth=0.015)
    for s in S[shown:]:
        s["visible"] = False

    # a chequered flag on a pole at each side, and the podium's own floodlight
    for side in (-1, 1):
        z = pz + side * (wide / 2 + 0.9)
        post("flag-pole", back + 0.5, 2.0, z, 0.08, 4.0, "#c9ccd0", metalness=0.7, roughness=0.4)
        block("flag", back + 0.5, 3.49, z - side * 0.64, 0.02, 0.96, 1.2, "#e8eaee", roughness=0.8,
              **({} if small else {"material": material("checker", joints=0.24, wave=0.5, contrast=1.0)}))
    floods = [("podium", [px + 5.0, 6.5, pz - 6.5], [px, 0.6, pz], 42)]
    post("podium-mast", px + 5.1, 3.2, pz - 6.55, 0.16, 6.4, "#8d9196", metalness=0.6)
    S.append(box(f"flood-lamp-{len(S)}", [px + 5.0, 6.55, pz - 6.5], [0.5, 0.35, 0.7], "#dfe4ea", emissive=0.05, aim_at=[px, 0.6, pz]))
    hairpin = max(turns, key=lambda c_: abs(t.curve[c_[2] % t.n]) * (1.0 if 8 < t.p[c_[2] % t.n][0] else 0.2))

    xmax = max(x for x, _ in t.p)
    for name, (x, z), aim in (("pit-south", (-30.0, -28.0), (2.0, -2.0)), ("pit-north", (-30.0, 28.0), (2.0, 12.0)),
                              ("far-south", (xmax + 16, -30.0), (xmax * 0.55, -26.0)), ("far-north", (xmax + 16, 30.0), (xmax * 0.55, 26.0))):
        top = 30.0
        floods.append((name, [x, top, z], [aim[0], 0.0, aim[1]], 52 if name == "pit-south" else 70))
        d = math.dist((x, z), aim)
        ux, uz = (aim[0] - x) / d, (aim[1] - z) / d
        post("mast", x, top * 0.25, z, 1.1, top * 0.5, "#8d9196", metalness=0.6)
        post("mast", x, top * 0.73, z, 0.65, top * 0.48, "#8d9196", metalness=0.6)
        back = (x - ux * 0.3, z - uz * 0.3)
        S.append(box(f"flood-frame-{len(S)}", [back[0], top, back[1]], [0.3, 2.9, 6.4], "#3a3d41", metalness=0.6, aim_at=[back[0] + ux, top, back[1] + uz]))
        for row in (-0.7, 0.7):
            for k in (-2.25, -0.75, 0.75, 2.25):
                lx, lz = x - uz * k, z + ux * k
                S.append(box(f"flood-lamp-{len(S)}", [lx, top + row, lz], [1.2, 0.35, 1.05], "#dfe4ea", emissive=0.05, aim_at=[lx + ux, top + row - 0.7, lz + uz]))

    # the engine's trees and bushes, set by hand: clumps of woods around, shrubs behind the barriers
    plants = []
    if not small:
        def woods(want, spread, keep):
            out, tries = [], 0
            while len(out) < want and tries < want * 40:
                tries += 1
                cx, cz = rnd.uniform(-95, 140), rnd.uniform(-135, 135)
                for _ in range(9):
                    x, z = cx + rnd.gauss(0, spread), cz + rnd.gauss(0, spread)
                    masted = any(math.dist((x, z), (f[1][0], f[1][2])) < 5 for f in floods)
                    if len(out) < want and t.clear_of((x, z), keep) and not in_pits(x, z, 14) and not (-2 < x < 30 and abs(z) < 40) and not masted and all(math.dist((x, z), q[:2]) > 16 for q in pads):
                        out.append((x, z))
            return out

        share = 1.0 if full else 0.5
        shrubs, tries = [], 0
        while len(shrubs) < int(320 * share) and tries < 8000:
            tries += 1
            i = rnd.randrange(t.n)
            q = t.side(i, rnd.choice((-1, 1)) * (WIDTH / 2 + rnd.uniform(9.0, 15.0)))
            if t.clear_of(q, WIDTH / 2 + 8.5) and not in_pits(*q, 6) and not (-2 < q[0] < 24 and abs(q[1]) < 38) and all(math.dist(q, p_[:2]) > 12 for p_ in pads):
                shrubs.append((q[0] + rnd.gauss(0, 0.8), q[1] + rnd.gauss(0, 0.8)))
        for kind, pts, size, width, colors, seed in (
                ("conifer", woods(int(170 * share), 4.5, WIDTH / 2 + 13), 6.2, 0.36, ["#14240f", "#1a2e14", "#0f1f12"], 3),
                ("tree", woods(int(80 * share), 5.5, WIDTH / 2 + 14), 5.0, 0.85, ["#1f3310", "#2a3f14", "#1a2c12"], 5),
                ("bush", shrubs, 0.85, 1.6, ["#1b2e10", "#263a14", "#314214"], 7)):
            plants.append(scatter(kind, len(pts), colors, size, seed=seed, size_var=0.35, width=width, points=pts))

    # the places where the model can stand
    apex = hairpin[2]
    inward = 0.8 if t.curve[apex % t.n] > 0 else -0.8
    cx, cz = t.side(apex - 2, inward)
    start = min(range(t.n), key=lambda i: math.dist(t.p[i], (0, 0)))
    lap = [(*t.side(start + k, -1.15), math.degrees(t.heading[(start + k) % t.n])) for k in range(0, t.n, 3)]
    # the pit lane from its entry to its exit, a point every unit or so
    lane = []
    for a, b in zip(pit_way, pit_way[1:]):
        n = max(1, round(math.dist(a, b)))
        for k in range(n):
            lane.append((a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n, math.degrees(math.atan2(b[0] - a[0], b[1] - a[1]))))
    lane.append((*pit_way[-1], lane[-1][2]))
    spots = [spot_at("track", -1.15, 0.0, 0.0, path=lap), spot_at("pits", PIT_LANE_X, 0.0, 0.0, path=lane, along=50, open=True),
             spot_at("podium", PODIUM_X, PODIUM_Z, 90.0, height=PODIUM_STEP)]

    lights = [hemisphere("#cfe0f2", "#6a6a52", intensity=HEMI_I), sun(SUN_AZ, SUN_EL, color="#ffe9c6", intensity=SUN_I)]
    # off by day; with the sun off, the first of them casts the shadow
    # the night's moon, listed before the floodlights so that it casts the shadow: the model then stands on the ground
    # wherever it is, however far from the masts
    moon = sun(SUN_AZ + 20, 58, color="#b4c4ea", intensity=MOON_I, id="moon")
    moon["enabled"] = False
    lights.append(moon)
    for name, at, aim, angle in floods:
        if name == "podium":
            # close by: far weaker than the masts, or it burns out the carpet
            lamp = spot("podium", [round(v, 3) for v in at], [round(v, 3) for v in aim], angle=angle, penumbra=1.0, color="#f4f6ff", intensity=FLOOD_I * PODIUM_SHARE)
            lamp["enabled"] = False
            lights.append(lamp)
            continue
        lamp = spot(f"flood-{name}", [round(v, 3) for v in at], [round(v, 3) for v in aim], angle=angle, penumbra=1.0, color="#eaf1ff", intensity=FLOOD_I, shadow=True)
        lamp["enabled"] = False
        lights.append(lamp)
    day = dict(zenith="#4f7fb8", horizon="#c3d4e2", sun_color="#fff1d6", ground="#56693a")
    night = dict(zenith="#03060d", horizon="#141d2e", sun_color="#c9d6f0", ground="#070a08")
    sky = sky_clouds(day["zenith"], day["horizon"], sun_azimuth=SUN_AZ, sun_elevation=SUN_EL, coverage=0.42, cloud_scale=0.9,
                     sun_color=day["sun_color"], haze=0.45, ground=day["ground"])

    def fade(path, a, b):
        """A target worth `a` by day and `b` by night."""
        return (path, b - a, a)

    targets = [fade("lights/sun/enabled", 1, 0), fade("lights/flood*/enabled", 0, 1), fade("lights/moon/enabled", 0, 1), fade("lights/podium/enabled", 0, 1), fade("lights/sky/intensity", HEMI_I, 0.55),
               fade("stage/exposure", 1.0, 1.05), fade("stage/environment", 0.55, 0.35), fade("sky/sun_glow", 1.0, 0.0),
               fade("solids/flood-lamp*/emissive", 0.05, 2.2), fade("solids/lamp*/emissive", 0.1, 1.1), fade("solids/window*/emissive", 0.0, 0.45), fade("solids/sign*/emissive", 0.5, 1.6)]
    for key in day:
        for i, ch in enumerate("rgb"):
            targets.append(fade(f"sky/{key}/{ch}", int(day[key][1 + 2 * i:3 + 2 * i], 16), int(night[key][1 + 2 * i:3 + 2 * i], 16)))
    params = [
        param("track_spot", "Location", 0, 2, 0, ["stage/spot"], group="Circuit", options=["On the track", "Pits", "Podium"], tab="place"),
        param("podium_backdrop", "Backdrop", 0, 1, 0, [("solids/bd-flag*/visible", -1.0, 1.0), "solids/bd-team*/visible"], group="Circuit", options=["Chequered flag", "Sponsors"], show_when=("track_spot", [2]), tab="place"),
        param("flag_diamond", "Lozenge", 0, 1, FLAG_DIAMOND, ["solids/bd-flag-field*/material/diamond"], group="Circuit", show_when=("podium_backdrop", [0]), tab="place"),
        param("flag_wave", "Ripple", 0, 1, FLAG_WAVE, ["solids/bd-flag-field*/material/wave"], group="Circuit", show_when=("podium_backdrop", [0]), tab="place"),
        param("flag_angle", "Orientation", 0, 90, 0, ["solids/bd-flag-field*/material/angle"], group="Circuit", unit="°", show_when=("podium_backdrop", [0]), tab="place"),
        param("flag_contrast", "Contrast", 0, 1, 1, ["solids/bd-flag-field*/material/contrast"], group="Circuit", show_when=("podium_backdrop", [0]), tab="place"),
        param("track_along", "Position on the circuit", 0, 100, 0, ["spots/track/along"], group="Circuit", unit="%", show_when=("track_spot", [0]), tab="place"),
        param("pit_along", "Position in the pit lane", 0, 100, 50, ["spots/pits/along"], group="Circuit", unit="%", show_when=("track_spot", [1]), tab="place"),
        param("ground_hills", "Hills", 0, 3, HILLS, ["ground/roll/height"], group="Circuit", tab="ground"),
        param("light_time", "Time of day", 0, 1, 0, targets, group="Light", options=["Day", "Night"], tab="sky"),
        param("light_floods", "Floodlights: power", 0, 8, FLOOD_I, ["lights/flood*/intensity", ("lights/podium/intensity", PODIUM_SHARE, 0.0)], group="Light", tab="structure"),
        param("start_lights", "Start lights", 0, 5, 5, [(f"solids/start-red{k}*/visible", 1.0, -float(k)) for k in range(5)], group="Light", tab="structure"),
        *common_params((SUN_AZ, SUN_EL)),
    ]
    # the sun's own settings mean nothing at night: shown by day only. Its size becomes the scene's, to be hidden with them
    params.append(param("sun_size", "Sun size", 0.2, 5, 1, ["sky/sun_size"], group="Scene sun", tab="sky"))
    by_day = param("", "", 0, 1, 0, [], show_when=("light_time", [0]))["show_when"]
    for p in params:
        if p["id"].startswith("sun_"):
            p["show_when"] = by_day
    S = [{**s, "position": [round(v, 3) for v in s["position"]], "size": [round(v, 3) for v in s["size"]],
          "aim_at": s["aim_at"] and [round(v, 3) for v in s["aim_at"]]} for s in S]
    for mark_ in P:
        for v in mark_["shape"].values():
            if "points" in v:
                v["points"] = [[round(a, 3), round(b, 3)] for a, b in v["points"]]
    return scene(lighting=lights, sky=sky,
                 ground=ground(tex(GRASS, roughness=0.97, material=None if small else material("grass", wear=0.45, stains=0.15)), size=MAP, horizon=True,
                               paint=P, roll=roll(HILLS, HILL_LENGTH, seed=SEED, flat=[-24.0, -HALF + 6, 22.0, HALF - 6], pads=pads), fog=fog(start=0.3, end=0.85, relative=True)),
                 solids=S, scatter=plants, spots=spots, exposure=1.0, environment_intensity=0.55, params=params if not small else params[:4])


if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    for level, name in (("full", "scene.json"), ("light", "scene.light.json"), ("min", "scene.min.json")):
        state = build(level)
        (here / name).write_text(json.dumps(state, separators=(",", ":")) + "\n")
        print(f"{THEME} {level}: {len(state['solids'])} solids, {len(state['ground']['paint'])} paint, {len(state['lighting'])} lights -> {name}")
