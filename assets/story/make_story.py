#!/usr/bin/env python3
"""Generate story-light.svg and story-dark.svg: monk-Clawd saves, parks and resumes a session.

Pure SVG + CSS keyframes. Every element's base style is its final frame, so static
renderers (resvg, GitHub's camo fallback) show the finished three-beat story.
Run: python3 make_story.py  (writes next to this file)
"""
from pathlib import Path

OUT = Path(__file__).resolve().parent
W, H = 900, 260
T = 22.0          # loop length in seconds; story runs ~0.5-11.5 s, then holds
PX = 5            # sprite pixel size
FLOOR = 238

THEMES = {
    "light": dict(bg="#f7f2e8", stone="#ddd3c3", mortar="#c7baa6", niche="#8a7d6c",
                  floor="#cfc2ad", floor2="#c2b49d", ink="#3b2f25", dim="#9c8f7f",
                  wood="#8a5a3a", wood2="#6e4529"),
    "dark": dict(bg="#1c1917", stone="#47403a", mortar="#37312c", niche="#120f0d",
                 floor="#36302b", floor2="#2d2824", ink="#ece3d6", dim="#7d7268",
                 wood="#7a4e31", wood2="#5c3a23"),
}
COMMON = {
    "O": "#D97757", "E": "#1f1410", "H": "#6b4a33", "h": "#553a27", "B": "#7a5439",
    "R": "#e3c48c", "C": "#8c3326", "c": "#6f261c", "P": "#f1e4c3", "L": "#f6ecd3",
    "l": "#6b4a33", "K": "#1e1b18", "G": "#7fd08a", "w": "#cfc6b8", "T": "#3fae5b",
    "Q": "#f4efe6", "q": "#b9ad9c", "Y": "#e9b949",
}

# Lighter habit and hood on dark, so the monk holds against the dark stone.
HABIT = {"dark": {"H": "#a8784f", "h": "#8a5f3c", "B": "#b98a5e"}}

# ---------------------------------------------------------------- sprites
MONK_BODY = """
....HHHHHHHH....
..HHHHHHHHHHHH..
.HHOOOOOOOOOOHH.
.HHOOEOOOOEOOHH.
.HHOOEOOOOEOOHH.
.HHOOOOOOOOOOHH.
OBBBBBBBBBBBBBBO
OBBBBBBBBBBBBBBO
.RRRRRRRRRRRRRR.
..BBBBBBRBBBBB..
..BBBBBBRBBBBB..
..hBBBBBBBBBBh..
"""
LEGS_A = """
...O......O.....
...O......O.....
"""
LEGS_B = """
.....O......O...
.....O......O...
"""
BOOK = """
CCCCCCCCCP
CCCCCCCCCP
CLLLLLLCCP
CLllllLCCP
CLLLLLLCCP
CLlllLLCCP
CLLLLLLCCP
CCCCCCCCCP
ccccccccc.
"""
OPEN_BOOK = """
.PPPPPPcPPPPPP.
PPllllPcPllllPP
PPPPPPPcPPPPPPP
PPlllPPcPPlllPP
PPPPPPPcPPPPPPP
CCCCCCCCCCCCCCC
"""
NOTE = """
LLLLLL
LllllL
LLLLLL
LlllLL
LLLLLL
"""
PANE = """
OOOOOOOOO
OKKKKKKKO
OKGKwwwKO
OKKKKKKKO
OKwwwwKKO
OKKKKKKKO
OOOOOOOOO
"""
PANE_TMUX = """
OOOOOOOOO
OKKKKKKKO
OKGKwwwKO
OKKKKKKKO
OKwwwwKKO
OTTTTTTTO
OOOOOOOOO
"""
QUILL = """
...Q
..QQ
.Qq.
Qq..
q...
"""
ARROW = """
....#...
....##..
########
########
....##..
....#...
"""

FONT = {
    "S": ".#### #.... #.... .###. ....# ....# ####.",
    "A": ".###. #...# #...# ##### #...# #...# #...#",
    "V": "#...# #...# #...# #...# #...# .#.#. ..#..",
    "E": "##### #.... #.... ####. #.... #.... #####",
    "P": "####. #...# #...# ####. #.... #.... #....",
    "R": "####. #...# #...# ####. #.#.. #..#. #...#",
    "K": "#...# #..#. #.#.. ##... #.#.. #..#. #...#",
    "U": "#...# #...# #...# #...# #...# #...# .###.",
    "M": "#...# ##.## #.#.# #.#.# #...# #...# #...#",
    "s": "..... ..... .#### #.... .###. ....# ####.",
    "n": "..... ..... ####. #...# #...# #...# #...#",
    "t": ".#... .#... ####. .#... .#... .#..# ..##.",
    "e": "..... ..... .###. #...# ##### #.... .###.",
    "r": "..... ..... #.##. ##..# #.... #.... #....",
    "l": ".##.. ..#.. ..#.. ..#.. ..#.. ..#.. .###.",
    "a": "..... ..... .###. ....# .#### #...# .####",
    ".": "..... ..... ..... ..... ..... ..... ..#..",
}


def sprite(art, x, y, px=PX, colors=None, extra=""):
    """ASCII art -> merged horizontal-run rects inside a <g>."""
    colors = colors or COMMON
    rows = [r for r in art.strip("\n").split("\n")]
    out = []
    for j, row in enumerate(rows):
        i = 0
        while i < len(row):
            ch = row[i]
            if ch in ".#" and ch not in colors:
                i += 1
                continue
            k = i
            while k < len(row) and row[k] == ch:
                k += 1
            out.append(f'<rect x="{x + i*px}" y="{y + j*px}" width="{(k-i)*px}" height="{px}" fill="{colors[ch]}"/>')
            i = k
    return f"<g{extra}>" + "".join(out) + "</g>"


def text(s, x, y, color, px=2):
    """Pixel-glyph text, 5x7 cells, 1-cell spacing. Returns (svg, width)."""
    out, cx = [], x
    for ch in s:
        if ch == " ":
            cx += 4 * px
            continue
        rows = FONT[ch].split()
        for j, row in enumerate(rows):
            i = 0
            while i < 5:
                if row[i] == "#":
                    k = i
                    while k < 5 and row[k] == "#":
                        k += 1
                    out.append(f'<rect x="{cx + i*px}" y="{y + j*px}" width="{(k-i)*px}" height="{px}"/>')
                    i = k
                else:
                    i += 1
        cx += 6 * px
    return f'<g fill="{color}">' + "".join(out) + "</g>", cx - x - px


def text_width(s, px=2):
    return sum(4 * px if c == " " else 6 * px for c in s) - px


# ---------------------------------------------------------------- animation
CSS = []


def anim(cls, frames, timing="ease-in-out"):
    """frames: [(seconds, css-decls)]. Base style = last frame. Holds first/last."""
    name = f"k-{cls}"
    kf = []
    if frames[0][0] > 0:
        kf.append((0.0, frames[0][1]))
    kf += frames
    if frames[-1][0] < T:
        kf.append((T, frames[-1][1]))
    body = " ".join(f"{t / T * 100:.3f}% {{ {d} }}" for t, d in kf)
    CSS.append(f"@keyframes {name} {{ {body} }}")
    CSS.append(f".{cls} {{ {frames[-1][1]} animation: {name} {T}s {timing} infinite; }}")
    return f' class="{cls}"'


def steps_anim(cls, windows, a, b, period=0.18, rest=None):
    """Toggle between decls a and b every `period` inside windows; `rest` elsewhere."""
    rest = rest or a
    frames = []
    for t0, t1 in windows:
        frames.append((t0 - 0.001, rest))
        t, flip = t0, False
        while t < t1:
            frames.append((t, b if flip else a))
            flip = not flip
            t += period
        frames.append((t1, rest))
    name = f"k-{cls}"
    kf = [(0.0, rest)] + frames + [(T, rest)]
    body = " ".join(f"{max(0, t) / T * 100:.3f}% {{ {d} }}" for t, d in kf)
    CSS.append(f"@keyframes {name} {{ {body} }}")
    CSS.append(f".{cls} {{ {rest} animation: {name} {T}s step-end infinite; }}")
    return f' class="{cls}"'


def tr(x, y=0):
    u = lambda v: "0" if v == 0 else f"{v}px"   # unitless zero keeps resvg happy
    return f"transform: translate({u(x)}, {u(y)});"


def op(v):
    return f"opacity: {v};"


# ---------------------------------------------------------------- pieces
def monk(x, y, legs_cls_prefix=None, walk=None):
    """Monk-Clawd at (x, y) top-left; 16x14 cells. Optional leg-swap while walking."""
    parts = [sprite(MONK_BODY, x, y)]
    ly = y + 12 * PX
    if walk:
        a = steps_anim(legs_cls_prefix + "a", walk, op(1), op(0), rest=op(1))
        b = steps_anim(legs_cls_prefix + "b", walk, op(0), op(1), rest=op(1))
        parts.append(sprite(LEGS_A, x, ly, extra=a))
        parts.append(sprite(LEGS_B, x, ly, extra=b))
    else:
        parts.append(sprite(LEGS_A, x, ly))
        parts.append(sprite(LEGS_B, x, ly))
    return "".join(parts)


def pane(x, y, art=PANE, glow_cls=None):
    halo = (f'<g{glow_cls or ""}>'
            f'<rect x="{x - 8}" y="{y - 8}" width="{9*PX + 16}" height="{7*PX + 16}" fill="#F0A070" opacity=".16"/>'
            f'<rect x="{x - 4}" y="{y - 4}" width="{9*PX + 8}" height="{7*PX + 8}" fill="#F0A070" opacity=".28"/>'
            f'</g>')
    return halo + sprite(art, x, y)


def wall_with_niche(x, c):
    """Cloister wall block with an arched niche and shelf. Returns (svg, niche_shelf_y, niche_cx)."""
    cols, rows = 28, 28
    top = FLOOR - rows * PX
    nx0, nx1 = 6, 22          # niche columns [nx0, nx1)
    ny0, ny_shelf = 2, 20     # niche top row, shelf row
    r = (nx1 - nx0) / 2
    out = []
    # arch-topped wall silhouette
    R = cols / 2
    for j in range(rows):
        for i in range(cols):
            cx, cy = i + 0.5 - R, j + 0.5
            if j < R and (cx * cx + (cy - R) ** 2) > R * R:
                continue
            inner_cx = i + 0.5 - (nx0 + r)
            in_niche = nx0 <= i < nx1 and ny0 <= j < ny_shelf and (
                j >= ny0 + r or inner_cx ** 2 + (j + 0.5 - (ny0 + r)) ** 2 <= r * r)
            col = c["niche"] if in_niche else (c["mortar"] if (j % 3 == 2 or (i + (j // 3) * 3) % 6 == 0) else c["stone"])
            out.append(f'<rect x="{x + i*PX}" y="{top + j*PX}" width="{PX}" height="{PX}" fill="{col}"/>')
    # shelf ledge
    out.append(f'<rect x="{x + (nx0-1)*PX}" y="{top + ny_shelf*PX}" width="{(nx1-nx0+2)*PX}" height="{PX}" fill="{c["mortar"]}"/>')
    return "".join(out), top + ny_shelf * PX, x + (nx0 + r) * PX


def lectern(x, c):
    """Lectern at x (left), top surface y returned."""
    top = FLOOR - 13 * PX
    out = [
        f'<rect x="{x}" y="{top}" width="{14*PX}" height="{PX*2}" fill="{c["wood"]}"/>',
        f'<rect x="{x}" y="{top + 2*PX}" width="{14*PX}" height="{PX}" fill="{c["wood2"]}"/>',
        f'<rect x="{x + 6*PX}" y="{top + 3*PX}" width="{2*PX}" height="{9*PX}" fill="{c["wood"]}"/>',
        f'<rect x="{x + 3*PX}" y="{FLOOR - PX}" width="{8*PX}" height="{PX}" fill="{c["wood2"]}"/>',
    ]
    return "".join(out), top


def floor(x0, x1, c):
    out = [f'<rect x="{x0}" y="{FLOOR}" width="{x1 - x0}" height="{PX*2}" fill="{c["floor"]}"/>']
    for x in range(x0, x1, 7 * PX):
        out.append(f'<rect x="{x}" y="{FLOOR}" width="{PX}" height="{PX*2}" fill="{c["floor2"]}"/>')
    return "".join(out)


def keycap(label, x, y, c):
    w = text_width(label) + 10
    g, _ = text(label, x + 5, y + 4, c["ink"])
    return (f'<rect x="{x}" y="{y}" width="{w}" height="22" fill="none" stroke="{c["ink"]}" stroke-width="2"/>'
            f'<rect x="{x + 1}" y="{y + 19}" width="{w - 2}" height="2" fill="{c["dim"]}"/>' + g), w


def header(word, key, cx, c, cls):
    tw = text_width(word, 3)
    kw = text_width(key) + 10
    total = tw + 12 + kw
    x = cx - total / 2
    g, _ = text(word, x, 18, c["ink"], px=3)
    k, _ = keycap(key, x + tw + 12, 16, c)
    return f"<g{cls}>{g}{k}</g>"


# ---------------------------------------------------------------- scene
def build(theme):
    CSS.clear()
    c = THEMES[theme]
    P = 300  # panel width
    body = []

    # beat timing (seconds)
    b1, b2, b3, end = 0.5, 4.2, 8.0, 11.6

    # labels: dim until their beat starts
    for n, (word, key, t0) in enumerate([("SAVE", "s", b1), ("PARK", "K", b2), ("RESUME", "Enter", b3)]):
        cls = anim(f"lab{n}", [(0, op(.3)), (t0, op(.3)), (t0 + .3, op(1))])
        body.append(header(word, key, P * n + P / 2, c, cls))

    # arrows between panels
    for n in (1, 2):
        ax = P * n - 16
        body.append(sprite(ARROW, ax, 128, px=4, colors={"#": c["dim"]}))
    g, _ = text("later", P * 2 - text_width("later") / 2, 160, c["dim"])
    body.append(g)

    # floors
    for n in range(3):
        body.append(floor(P * n + 24, P * n + P - 24, c))
    defs = "".join(f'<clipPath id="p{n}"><rect x="{P*n + 24}" y="0" width="{P - 48}" height="{H}"/></clipPath>' for n in range(3))

    monk_y = FLOOR - 14 * PX

    # ---- beat 1: SAVE ------------------------------------------------------
    s1 = []
    lx = 150
    lec, ltop = lectern(lx, c)
    s1.append(lec)
    bx, by = lx + 2 * PX, ltop - 9 * PX          # closed book on lectern
    obx, oby = lx - PX // 2 * 0, ltop - 6 * PX    # open book
    px_, py_ = bx + PX // 2, by - 5 * PX          # pane final: peeks out top of book
    # pane: floats above open book, then sinks into the book
    pane_cls = anim("pane1", [(0, tr(0, -44)), (b1 + 2.2, tr(0, -44)), (b1 + 3.1, tr(0, 0))])
    glow1 = anim("glow1", [(0, op(.4)), (b1 + .4, op(1)), (b1 + 1.0, op(.5)), (b1 + 1.6, op(1)), (b1 + 2.2, op(.6)), (b1 + 3.1, op(1))])
    s1.append(f"<g{pane_cls}>" + pane(px_, py_, glow_cls=glow1) + "</g>")
    # open book visible until it closes
    s1.append(sprite(OPEN_BOOK, lx - PX // 2, ltop - 6 * PX,
                     extra=anim("ob1", [(0, op(1)), (b1 + 3.0, op(1)), (b1 + 3.1, op(0))], "step-end")))
    s1.append(sprite(BOOK, bx, by, extra=anim("cb1", [(0, op(0)), (b1 + 3.0, op(0)), (b1 + 3.1, op(1))], "step-end")))
    # note: written line by line in the air, then stuck on the cover
    nx, ny = bx + PX, by + 2 * PX
    note_cls = anim("note1", [(0, tr(-56, -34) + op(0)), (b1, tr(-56, -34) + op(0)), (b1 + .2, tr(-56, -34) + op(1)),
                              (b1 + 2.3, tr(-56, -34) + op(1)), (b1 + 3.2, tr(0, 0) + op(1))])
    nl1 = anim("nl1", [(0, "transform: scale(0, 1);"), (b1 + .4, "transform: scale(0, 1);"), (b1 + 1.1, "transform: scale(1);")], "steps(4, end)")
    nl2 = anim("nl2", [(0, "transform: scale(0, 1);"), (b1 + 1.2, "transform: scale(0, 1);"), (b1 + 1.8, "transform: scale(1);")], "steps(3, end)")
    s1.append(f'<g{note_cls}>'
              f'<rect x="{nx}" y="{ny}" width="{6*PX}" height="{5*PX}" fill="{COMMON["L"]}"/>'
              f'<rect{nl1} x="{nx + PX}" y="{ny + PX}" width="{4*PX}" height="{PX}" fill="{COMMON["l"]}"/>'
              f'<rect{nl2} x="{nx + PX}" y="{ny + 3*PX}" width="{3*PX}" height="{PX}" fill="{COMMON["l"]}"/>'
              f'</g>')
    # monk with quill, writing
    mx = 66
    s1.append(monk(mx, monk_y))
    quill = anim("quill1", [(0, tr(0, 0))] + [(b1 + .3 + i * .2, tr(2 if i % 2 else -2, -2 if i % 2 else 0)) for i in range(8)]
                 + [(b1 + 2.0, tr(0, 0))], "steps(1, end)")
    s1.append(sprite(QUILL, mx + 15 * PX, monk_y + 3 * PX, extra=quill))
    body.append(f'<g clip-path="url(#p0)">{"".join(s1)}</g>')

    # ---- beat 2: PARK ------------------------------------------------------
    s2 = []
    wx = P + 80
    wall, shelf_y, ncx = wall_with_niche(wx, c)
    s2.append(wall)
    nbx, nby = int(ncx - 5 * PX), shelf_y - 9 * PX           # book resting in the niche
    # monk walks in from left, holds, walks out right
    stop = ncx - 8 * PX - 8
    start2 = (P + 24) - 30 * PX - stop          # monk and carried book begin fully off-panel
    walk_in, walk_out = (b2, b2 + 1.4), (b2 + 2.6, b2 + 3.6)
    m2 = anim("m2", [(0, tr(start2) + op(1)), (walk_in[0], tr(start2) + op(1)),
                     (walk_in[1], tr(0) + op(1)), (walk_out[0], tr(0) + op(1)),
                     (walk_out[1] - .2, tr(120) + op(1)), (walk_out[1], tr(140) + op(0))], "linear")
    s2.append(f"<g{m2}>" + monk(stop, monk_y, "lg2", [walk_in, walk_out]) + "</g>")
    # book: carried at the monk's hands, then lifted onto the shelf
    carry = (stop + 12 * PX - nbx, monk_y + 5 * PX - nby)   # held at the right arm, face stays visible
    bk2 = anim("bk2", [(0, tr(carry[0] + start2, carry[1])), (walk_in[0], tr(carry[0] + start2, carry[1])),
                       (walk_in[1], tr(*carry)), (walk_in[1] + .3, tr(carry[0], carry[1] - 12)), (walk_in[1] + .9, tr(0, 0))], "linear")
    pane2 = anim("pane2", [(0, op(1)), (walk_in[1] + 1.0, op(1)), (walk_in[1] + 2.0, op(.28))])
    s2.append(f"<g{bk2}><g{pane2}>" + pane(nbx + PX // 2, nby - 5 * PX) + "</g>" + sprite(BOOK, nbx, nby) + "</g>")
    body.append(f'<g clip-path="url(#p1)">{"".join(s2)}</g>')

    # ---- beat 3: RESUME ----------------------------------------------------
    s3 = []
    wx3 = 2 * P + 40
    wall3, shelf3, ncx3 = wall_with_niche(wx3, c)
    s3.append(wall3)
    nbx3, nby3 = int(ncx3 - 5 * PX), shelf3 - 9 * PX
    # parked book waits in the niche; the monk comes back and opens it there
    s3.append(f'<g{anim("nb3", [(0, op(1)), (b3 + 1.8, op(1)), (b3 + 1.9, op(0))], "step-end")}>'
              + f'<g opacity=".28">{pane(nbx3 + PX // 2, nby3 - 5 * PX)}</g>' + sprite(BOOK, nbx3, nby3) + "</g>")
    obx3, oby3 = int(ncx3 - 7.5 * PX), shelf3 - 6 * PX
    s3.append(sprite(OPEN_BOOK, obx3, oby3, extra=anim("ob3", [(0, op(0)), (b3 + 1.8, op(0)), (b3 + 1.9, op(1))], "step-end")))
    p3x, p3y = int(ncx3 - 4.5 * PX), oby3 - 9 * PX
    rise = anim("pane3", [(0, tr(0, 6 * PX) + op(0)), (b3 + 2.0, tr(0, 6 * PX) + op(0)), (b3 + 2.2, tr(0, 6 * PX) + op(.5)),
                          (b3 + 3.1, tr(0, 0) + op(1))], "ease-out")
    glow3 = anim("glow3", [(0, op(.3)), (b3 + 3.1, op(.3)), (b3 + 3.4, op(1))])
    s3.append(f"<g{rise}>" + pane(p3x, p3y, PANE_TMUX, glow_cls=glow3) + "</g>")
    stop3 = wx3 + 25 * PX
    walk3 = (b3, b3 + 1.5)
    m3 = anim("m3", [(0, tr(130)), (walk3[0], tr(130)), (walk3[1], tr(0))], "linear")
    s3.append(f"<g{m3}>" + monk(stop3, monk_y, "lg3", [walk3]) + "</g>")
    body.append(f'<g clip-path="url(#p2)">{"".join(s3)}</g>')

    CSS.append(".nl1, .nl2 { transform-box: fill-box; transform-origin: left center; }")
    css = "\n".join(CSS)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" '
            f'shape-rendering="crispEdges" role="img" aria-label="claustro: save a Claude session with a note (s), '
            f'park it (K), resume it later in a new tmux window (Enter)">\n'
            f"<style>\n{css}\n</style>\n<defs>{defs}</defs>\n"
            f'<rect width="{W}" height="{H}" rx="12" fill="{c["bg"]}"/>\n'
            + "\n".join(body) + "\n</svg>\n")


if __name__ == "__main__":
    base = dict(COMMON)
    for theme in THEMES:
        COMMON.clear()
        COMMON.update(base, **HABIT.get(theme, {}))
        (OUT / f"story-{theme}.svg").write_text(build(theme))
        print("wrote", OUT / f"story-{theme}.svg")
