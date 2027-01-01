#!/usr/bin/env python3
"""A race circuit in the countryside: cartoon, open, with a generated layout.

Family: open, cartoon. Budget: full ~1100 solids / ~900 paint shapes, light ~600 solids, min paint and a few solids; 1-2 lights.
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

THEME = "cartoon-racetrack"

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
LINE_Z = -4.2      # the finish line, just behind the model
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

    # mown stripes
    if not small:
        for k in range(-20, 21):
            mark("mow", p_rect((30, k * 8.0), (170, 4.0)), GRASS_STRIPE, 0, roughness=0.95)

    # gravel traps and painted run-off outside the corners
    for n, (a, b, apex) in enumerate(turns):
        out = -1 if t.curve[apex % t.n] > 0 else 1
        mark("trap", p_line(t.line(a - 3, b + 6, out * (WIDTH / 2 + 4.2)), 4.6), GRAVEL, 1, roughness=1.0, material=None if small else material(wear=0.6, stains=0.25))
        mark("runoff", p_line(t.line(a, b + 4, out * (WIDTH / 2 + 1.35)), 1.1), (GREEN, BLUE)[n % 2], 2, wear=0.35)

    # the road, the pit lane and its ways in and out, the paddock
    loop = t.p + t.p[:2]
    mark("track", p_line(loop, WIDTH), ASPHALT, 3, roughness=0.72, material=asphalt)
    pit_way = [(-1.6, -HALF + 1), (-3.6, -HALF + 6), (PIT_LANE_X, -HALF + 15), (PIT_LANE_X, HALF - 15), (-3.6, HALF - 6), (-1.6, HALF - 1)]
    mark("pit-lane", p_line(pit_way, PIT_LANE_W), PIT_ASPHALT, 3, roughness=0.7, material=asphalt)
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
    for i in range(10):
        for j in range(3):
            mark("check", p_rect((-WIDTH / 2 + 0.3 + i * (WIDTH - 0.6) / 9, LINE_Z + j * 0.45), ((WIDTH - 0.6) / 9, 0.45)), WHITE if (i + j) % 2 else RUBBER, 6)
    for k in range(10):
        x, z = (-1.15 if k % 2 == 0 else 1.15), LINE_Z - 2.2 - k * 3.4
        mark("grid", p_line([(x - 0.85, z - 0.9), (x - 0.85, z), (x + 0.85, z), (x + 0.85, z - 0.9)], 0.11), WHITE, 6, wear=0.2)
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
            x, z = (-1.15 if k % 2 == 0 else 1.15), LINE_Z - 2.2 - k * 3.4
            for d in (-0.45, 0.45):
                mark("launch", p_line([(x + d, z - 0.6), (x + d, z + 0.9 + rnd.uniform(0, 1.0))], 0.11), RUBBER, 7, wear=1.0)

    # guard rails on both sides, with a catch fence behind them; none where the track or the pits are
    fence = not small
    for side in (-1, 1):
        step = 6
        wide = [7.2 if any((i - a + 7) % t.n <= b - a + 19 and (-1 if t.curve[apex % t.n] > 0 else 1) == side for a, b, apex in turns) else 3.4 for i in range(t.n)]
        margin = [sum(wide[(i + k) % t.n] for k in range(-9, 10)) / 19 for i in range(t.n)]
        for i in range(0, t.n - step // 2, step):
            off, far = side * (WIDTH / 2 + margin[i]), side * (WIDTH / 2 + margin[(i + step) % t.n])
            a_, b_ = t.side(i, off), t.side(i + step, far)
            mid = ((a_[0] + b_[0]) / 2, (a_[1] + b_[1]) / 2)
            if not t.clear_of(mid, WIDTH / 2 + 2.0) or in_pits(*mid) or math.dist(a_, b_) > step * STEP * 3.0:
                continue
            bar("rail", a_, b_, 0.3, 0.1, 0.3, "#9ea3a6", roughness=0.35, metalness=0.7)
            post("rail-post", a_[0], 0.2, a_[1], 0.12, 0.4, "#4a4d50", metalness=0.6)
            if fence and (i // step) % 2 == 0:
                q = t.side(i, off + side * 0.7)
                post("fence-post", q[0], 1.0, q[1], 0.09, 2.0, "#3c3f42", metalness=0.6)
            if fence:
                q, q2 = t.side(i, off + side * 0.7), t.side(i + step, far + side * 0.7)
                for y in (1.15, 1.95):
                    bar("fence-wire", q, q2, y, 0.035, 0.035, "#55595d", metalness=0.6)

    # tyre walls at the outside of the corners
    if not small:
        for a, b, apex in turns:
            out = -1 if t.curve[apex % t.n] > 0 else 1
            for k in range(-6, 13, 2 if full else 3):
                q = t.side(apex + k, out * (WIDTH / 2 + 6.6))
                if t.clear_of(q, WIDTH / 2 + 1.5) and not in_pits(*q):
                    post("tyres", q[0], 0.36, q[1], 0.95, 0.72, "#17181a", roughness=0.95)
                    post("tyres-band", q[0], 0.62, q[1], 0.97, 0.1, (RED, WHITE)[k % 2], roughness=0.8)

    # pit wall, with its posts and screens
    for k in range(int((2 * HALF - 34) / 4)):
        z = -HALF + 19 + k * 4
        block("pit-wall", PIT_WALL_X, 0.33, z, 0.4, 0.66, 3.96, "#c9c8c2")
        if not small:
            block("pit-wall-red", PIT_WALL_X, 0.69, z, 0.44, 0.06, 3.96, RED)
            post("pit-pole", PIT_WALL_X, 1.3, z - 2, 0.08, 1.3, "#6a6e72", metalness=0.6)
            bar("pit-wire", (PIT_WALL_X, z - 2), (PIT_WALL_X, z + 2), 1.9, 0.035, 0.035, "#55595d")

    # garages and the floor above them
    length = GARAGES * GARAGE_W
    deep, back = 5.0, GARAGE_X - 5.0
    block("pit-back", back, 1.5, 0, 0.3, 3.0, length, "#77756f")
    block("pit-roof", GARAGE_X - deep / 2 + 0.5, 3.15, 0, deep + 1.0, 0.3, length + 0.6, "#b9b7b0")
    block("pit-upper", GARAGE_X - deep / 2, 4.3, 0, deep - 0.6, 2.0, length, "#cfcdc6")
    block("pit-glass", GARAGE_X - 0.22, 4.4, 0, 0.1, 1.1, length - 0.6, "#1d2b36", roughness=0.12, metalness=0.7)
    block("pit-top", GARAGE_X - deep / 2 + 0.6, 5.45, 0, deep + 0.6, 0.22, length + 1.0, "#4a4d52")
    teams = [RED, "#1f3f8f", "#d8d8d8", "#127a54", "#c96a12", "#222428", YELLOW, "#7a1f6a", "#2a86a8"]
    for k in range(GARAGES + 1):
        z = (k - GARAGES / 2) * GARAGE_W
        block("pit-pillar", GARAGE_X - deep / 2, 1.5, z, deep, 3.0, 0.35, "#c6c4bd")
        if k < GARAGES:
            block("pit-sign", GARAGE_X + 0.06, 2.72, z + GARAGE_W / 2, 0.08, 0.55, GARAGE_W - 0.5, teams[k % len(teams)])
            if full:
                block("pit-door", GARAGE_X - 0.05, 2.3, z + GARAGE_W / 2, 0.08, 0.3, GARAGE_W - 0.4, "#8e9194", metalness=0.5, roughness=0.4)
                block("pit-bench", back + 0.7, 0.45, z + GARAGE_W / 2, 0.8, 0.9, 3.0, "#8a2420" if k % 2 else "#2b2f36")
                for j in (-1, 1):
                    for y in (0.25, 0.66):
                        post("pit-tyre", back + 0.8, y, z + GARAGE_W / 2 + j * 2.2, 0.85, 0.4, "#17181a", roughness=0.95)

    # grandstand across the straight: steps, spectators' seats, a roof
    seats = ["#b4302a", "#d8d5cd", "#2b4f86", "#3a3d42"]
    for bloc, zc in enumerate((-22.0, 0.0, 22.0)):
        x0 = 11.0
        if not t.clear_of((x0 + 6, zc - 9), WIDTH + 6) or not t.clear_of((x0 + 6, zc + 9), WIDTH + 6):
            continue
        for k in range(6):
            x, h = x0 + k * 1.15, 0.8 + k * 0.62
            block("stand-step", x, h / 2, zc, 1.15, h, 20, "#8f8d88")
            if full:
                for j in range(8):
                    block("stand-seats", x - 0.15, h + 0.16, zc - 8.75 + j * 2.5, 0.5, 0.32, 2.2, seats[(j + k * 3 + bloc) % len(seats)])
            elif not small:
                block("stand-seats", x - 0.15, h + 0.16, zc, 0.5, 0.32, 19.4, seats[(k + bloc) % len(seats)])
        block("stand-back", x0 + 7.0, 3.4, zc, 0.3, 6.8, 20, "#76797d")
        block("stand-roof", x0 + 3.2, 7.0, zc, 8.6, 0.22, 20.6, "#d9d9d6", metalness=0.3, roughness=0.5)
        for j in (-10, 0, 10):
            post("stand-post", x0 - 0.7, 3.5, zc + j, 0.2, 7.0, "#5a5e63", metalness=0.6)
        block("stand-barrier", x0 - 1.0, 0.45, zc, 0.15, 0.9, 20, WHITE)

    # start gantry with its lights
    for x in (-WIDTH / 2 - 1.9, WIDTH / 2 + 1.9):
        post("gantry-post", x, 2.6, LINE_Z - 0.6, 0.2, 5.2, "#3c3f43", metalness=0.7, roughness=0.4)
    bar("gantry-beam", (-WIDTH / 2 - 2.0, LINE_Z - 0.6), (WIDTH / 2 + 2.0, LINE_Z - 0.6), 5.1, 0.45, 0.6, "#202226", roughness=0.5)
    for k in range(5):
        x = -1.4 + k * 0.7
        S.append(sphere(f"start-lamp-{k}", [x, 4.68, LINE_Z - 0.4], [0.32, 0.32, 0.32], "#ff2a1a", emissive=1.2))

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

    # floodlight masts
    if not small:
        for i in range(0, t.n, int(34 / STEP)):
            q = t.side(i, -(WIDTH / 2 + 9.5))
            if t.clear_of(q, WIDTH / 2 + 3) and not in_pits(*q, 3) and not (8 < q[0] < 20 and abs(q[1]) < 34):
                post("mast", q[0], 5.0, q[1], 0.24, 10.0, "#8a8e93", metalness=0.7)
                S.append(box(f"mast-head-{len(S)}", [q[0], 10.1, q[1]], [0.9, 0.35, 0.9], "#e9e9e2", emissive=0.25, aim_at=[q[0], 11.0, q[1]]))

    # the forest around, in clumps
    want = {"full": 420, "light": 200, "min": 0}[level]
    placed, tries = 0, 0
    while placed < want and tries < want * 40:
        tries += 1
        cx, cz = rnd.uniform(-95, 140), rnd.uniform(-135, 135)
        for _ in range(9):
            x, z = cx + rnd.gauss(0, 4.5), cz + rnd.gauss(0, 4.5)
            if placed >= want or not t.clear_of((x, z), WIDTH / 2 + 12) or in_pits(x, z, 14) or (-2 < x < 30 and abs(z) < 40):
                continue
            h = rnd.uniform(3.6, 7.5)
            S.append(cone(f"tree-{len(S)}", [x, h / 2 + 0.2, z], [h * 0.42, h, h * 0.42], rnd.choice(["#22391f", "#2c4522", "#35501f", "#1a2e1c"]), roughness=1.0))
            placed += 1

    # the places where the model can stand
    hairpin = max(turns, key=lambda c_: abs(t.curve[c_[2] % t.n]) * (1.0 if 8 < t.p[c_[2] % t.n][0] else 0.2))
    apex = hairpin[2]
    inward = 0.8 if t.curve[apex % t.n] > 0 else -0.8
    cx, cz = t.side(apex - 2, inward)
    spots = [spot_at("finish", -1.15, 0.0, 0.0),
             spot_at("corner", cx, cz, math.degrees(t.heading[(apex - 2) % t.n])),
             spot_at("pits", (GARAGE_X + PIT_LANE_X - PIT_LANE_W / 2) / 2 + 0.1, -0.2, 0.0)]

    lights = [hemisphere("#cfe0f2", "#6a6a52", intensity=HEMI_I), sun(SUN_AZ, SUN_EL, color="#ffe9c6", intensity=SUN_I)]
    sky = sky_clouds("#4f7fb8", "#c3d4e2", sun_azimuth=SUN_AZ, sun_elevation=SUN_EL, coverage=0.42, cloud_scale=0.9, haze=0.45, ground=GRASS)
    params = [
        param("track_spot", "Location", 0, 2, 0, ["stage/spot"], group="Circuit", options=["Finish line", "Corner", "Pits"], tab="structure"),
        param("light_hemi", "Ambient light on the model", 0, 3, HEMI_I, ["lights/sky/intensity"], group="Light", tab="structure"),
        param("light_sun", "Sunlight", 0, 6, SUN_I, ["lights/sun/intensity"], group="Light", tab="structure"),
        *common_params((SUN_AZ, SUN_EL)),
    ]
    S = [{**s, "position": [round(v, 3) for v in s["position"]], "size": [round(v, 3) for v in s["size"]],
          "aim_at": s["aim_at"] and [round(v, 3) for v in s["aim_at"]]} for s in S]
    for mark_ in P:
        for v in mark_["shape"].values():
            if "points" in v:
                v["points"] = [[round(a, 3), round(b, 3)] for a, b in v["points"]]
    return scene(lighting=lights, sky=sky,
                 ground=ground(tex(GRASS, procedural="noise", tile_size=420.0, roughness=0.97, bump=0.8, anti_tiling=True), size=MAP, horizon=True,
                               paint=P, fog=fog(start=0.3, end=0.85, color="#c3d4e2", relative=True)),
                 solids=S, spots=spots, exposure=1.0, environment_intensity=0.55, params=params if not small else params[:1])


if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    for level, name in (("full", "scene.json"), ("light", "scene.light.json"), ("min", "scene.min.json")):
        state = build(level)
        (here / name).write_text(json.dumps(state, separators=(",", ":")) + "\n")
        print(f"{THEME} {level}: {len(state['solids'])} solids, {len(state['ground']['paint'])} paint, {len(state['lighting'])} lights -> {name}")
