#!/usr/bin/env python3
"""Generate the illuminated-manuscript README banners (light and dark)."""
import math
import os
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen

OUT = os.path.dirname(os.path.abspath(__file__))
FONTS = "/usr/share/fonts/gsfonts/"
W, H = 1280, 320

THEMES = {
    "light": dict(
        page="#F3E7CF", page_edge="#E4D2AE", frame="#8C5A2B", ink="#2B1D14",
        ink_soft="#6E5843", rule="#D8C29A", margin_rule="#D9937A",
        gold="#C9952A", gold_hi="#F0CF6A", gold_lo="#8E6418",
        verm="#B83A26", verm_hi="#D9623F", lapis="#2D5687", lapis_hi="#4E7BB0",
        leaf="#4F7A3A", leaf_hi="#79A257", tagline="#B83A26",
        hood="#5E3B1E", hood_lo="#432914", habit="#7A4C27", habit_lo="#5E3A1D",
        rope="#E2C17E", outline="#2B1D14", fig_outline="#2B1D14",
        wood="#7A4C27", wood_lo="#553317", vellum="#FBF5E6", vellum_line="#C9B58F",
    ),
    "dark": dict(
        page="#211A14", page_edge="#2E251C", frame="#C9952A", ink="#F1E3C6",
        ink_soft="#B9A585", rule="#3A2F24", margin_rule="#6A3426",
        gold="#D9A53A", gold_hi="#F5D77E", gold_lo="#9A6E1E",
        verm="#C9462F", verm_hi="#E5704C", lapis="#2D5687", lapis_hi="#5584BC",
        leaf="#5E8C45", leaf_hi="#8DB866", tagline="#E5866A",
        hood="#7A4C27", hood_lo="#5A381C", habit="#93603A", habit_lo="#6F4627",
        rope="#E8C987", outline="#0F0B08", fig_outline="#5C4630",
        wood="#8A5A32", wood_lo="#63401F", vellum="#F1E3C6", vellum_line="#B9A27A",
    ),
}

CLAWD = "#D97757"
CLAWD_LO = "#B85F42"
EYE = "#1F140E"


def text_path(font_file, text, size, x, y, track=0.0):
    font = TTFont(FONTS + font_file)
    gs = font.getGlyphSet()
    cmap = font.getBestCmap()
    scale = size / font["head"].unitsPerEm
    out, cx = [], x
    for ch in text:
        name = cmap[ord(ch)]
        pen = SVGPathPen(gs)
        tpen = TransformPen(pen, (scale, 0, 0, -scale, cx, y))
        gs[name].draw(tpen)
        out.append(pen.getCommands())
        cx += gs[name].width * scale + track
    return " ".join(out), cx - track - x


def rects(cells, u, ox, oy, fill):
    return "".join(
        f'<rect x="{ox + c * u}" y="{oy + r * u}" width="{u}" height="{u}" fill="{fill}"/>'
        for r, c in cells
    )


def sprite(rows, u, ox, oy, palette):
    """Draw a char-grid sprite, merging horizontal runs of the same colour."""
    out = []
    for r, row in enumerate(rows):
        c = 0
        while c < len(row):
            ch = row[c]
            if ch == ".":
                c += 1
                continue
            run = c
            while run < len(row) and row[run] == ch:
                run += 1
            out.append(
                f'<rect x="{ox + c * u}" y="{oy + r * u}" width="{(run - c) * u}" '
                f'height="{u}" fill="{palette[ch]}"/>'
            )
            c = run
    return "".join(out)


def outlined(fragment, color, k=3):
    """Prefix a fragment of rects with the same rects grown by k px in one colour."""
    import re
    out = []
    for m in re.finditer(r'<rect x="([\d.-]+)" y="([\d.-]+)" width="([\d.]+)" height="([\d.]+)"', fragment):
        x, y, w, h = map(float, m.groups())
        out.append(f'<rect x="{x-k:g}" y="{y-k:g}" width="{w+2*k:g}" height="{h+2*k:g}" fill="{color}"/>')
    return "".join(out) + fragment


def drop_cap(t, ox, oy, u):
    """Pixel initial C: gold frame, lapis diapered field, vermilion letter."""
    n = 25
    s = []
    s.append(f'<rect x="{ox}" y="{oy}" width="{n*u}" height="{n*u}" fill="{t["gold"]}"/>')
    s.append(f'<rect x="{ox}" y="{oy}" width="{n*u}" height="{u}" fill="{t["gold_hi"]}"/>')
    s.append(f'<rect x="{ox}" y="{oy}" width="{u}" height="{n*u}" fill="{t["gold_hi"]}"/>')
    s.append(f'<rect x="{ox}" y="{oy+(n-1)*u}" width="{n*u}" height="{u}" fill="{t["gold_lo"]}"/>')
    s.append(f'<rect x="{ox+(n-1)*u}" y="{oy}" width="{u}" height="{n*u}" fill="{t["gold_lo"]}"/>')
    # dark ink line then lapis field
    s.append(f'<rect x="{ox+2*u}" y="{oy+2*u}" width="{(n-4)*u}" height="{(n-4)*u}" fill="{t["outline"]}"/>')
    s.append(f'<rect x="{ox+3*u}" y="{oy+3*u}" width="{(n-6)*u}" height="{(n-6)*u}" fill="{t["lapis"]}"/>')
    # diaper pattern: small gold-ish dots on a lattice
    dots = [(r, c) for r in range(4, n - 4) for c in range(4, n - 4)
            if (r + c) % 4 == 0 and (r - c) % 4 == 0]
    s.append(rects(dots, u, ox, oy, t["lapis_hi"]))
    # corner gold studs
    for (r, c) in [(3, 3), (3, n - 4), (n - 4, 3), (n - 4, n - 4)]:
        s.append(rects([(r, c)], u, ox, oy, t["gold_hi"]))

    cx = cy = (n - 1) / 2
    ro, ri = 8.6, 4.6
    letter, hl, shade = set(), set(), set()
    for r in range(n):
        for c in range(n):
            dx, dy = c - cx, r - cy
            d = math.hypot(dx * 0.95, dy)
            a = math.degrees(math.atan2(dy, dx))
            if ri <= d <= ro and not (-38 < a < 38):
                letter.add((r, c))
    # serifs on the terminals
    for (r, c) in [(4, 16), (4, 17), (5, 17), (20, 16), (20, 17), (19, 17),
                   (3, 15), (21, 15), (5, 18), (19, 18)]:
        letter.add((r, c))
    for (r, c) in letter:
        if (r - 1, c) not in letter or (r, c - 1) not in letter:
            hl.add((r, c))
        elif (r + 1, c) not in letter or (r, c + 1) not in letter:
            shade.add((r, c))
    # outline around the letter
    ring = set()
    for (r, c) in letter:
        for dr in (-1, 0, 1):
            for dc in (-1, 0, 1):
                p = (r + dr, c + dc)
                if p not in letter:
                    ring.add(p)
    s.append(rects(sorted(ring), u, ox, oy, t["outline"]))
    s.append(rects(sorted(letter), u, ox, oy, t["verm"]))
    s.append(rects(sorted(c for c in hl if c[0] < cy), u, ox, oy, t["verm_hi"]))
    # gold spine running inside the bowl
    spine = [(r, c) for (r, c) in letter
             if abs(math.hypot((c - cx) * 0.95, r - cy) - 6.6) < 0.5]
    s.append(rects(spine, u, ox, oy, t["gold_hi"]))
    # a small vine curling in the counter
    petals = [(10, 12), (14, 12), (12, 10), (12, 14), (11, 11), (11, 13), (13, 11), (13, 13)]
    s.append(rects(petals, u, ox, oy, t["vellum"]))
    s.append(rects([(11, 12), (13, 12), (12, 11), (12, 13)], u, ox, oy, t["verm"]))
    s.append(rects([(12, 12)], u, ox, oy, t["gold_hi"]))
    return "".join(s)


def border_vine(t, x0, x1, y, u, top):
    """Pixel vine: drops from the drop cap, then runs along the foot of the page."""
    s = []
    # vertical drop from the cap
    s.append(f'<rect x="{x0}" y="{top}" width="{u}" height="{y-top}" fill="{t["leaf"]}"/>')
    col = 0
    x = x0
    k = 0
    while x < x1:
        off = (0, 0, -1, -1, 0, 0, 1, 1)[k % 8]
        s.append(f'<rect x="{x}" y="{y+off*u}" width="{u}" height="{u}" fill="{t["leaf"]}"/>')
        x += u
        k += 1
    i = 0
    x = x0 + 28
    while x < x1 - 20:
        kind = i % 4
        if kind in (0, 2):
            up = kind == 0
            rows = (["..LL", ".LLl", "LLl.", "L..."] if up else
                    ["L...", "LLl.", ".LLl", "..LL"])
            yy = y - 4 * u if up else y + u
            s.append(sprite(rows, u, x, yy, {"L": t["leaf"], "l": t["leaf_hi"]}))
        elif kind == 1:
            s.append(sprite([".g.", "gGg", ".g."], u, x, y - 4 * u,
                            {"g": t["gold"], "G": t["gold_hi"]}))
            s.append(f'<rect x="{x+u}" y="{y-u}" width="{u}" height="{u}" fill="{t["leaf"]}"/>')
        else:
            s.append(sprite([".r.", "rRr", ".r."], u, x, y + u,
                            {"r": t["verm"], "R": t["gold_hi"]}))
        x += 36
        i += 1
    return "".join(s)


def lectern(t, ox, oy, u):
    rows = [
        "..vvvvv..vvvvv..",
        ".vvvvvvVVvvvvvv.",
        ".vVVVVvVVvVVVVv.",
        "vvvvvvvVVvvvvvvv",
        "vvVVVvvVVvVVVVvv",
        "vvvvvvvVVvvvvvvv",
        "wwwwwwwwwwwwwwww",
        "WWWWWWWrWWWWWWWW",
        "..WDDDDrDDDDDW..",
        "......DrD.......",
        "......Dr........",
        "......DDD.......",
        "......DDD.......",
        "......DDD.......",
        "....dDDDDDd.....",
        "..dddddddddddd..",
    ]
    pal = {"v": t["vellum"], "V": t["vellum_line"], "w": t["verm"], "r": t["verm_hi"],
           "W": t["wood_lo"], "D": t["wood"], "d": t["wood_lo"]}
    return outlined(sprite(rows, u, ox, oy, pal), t["outline"], 2)


def clawd_monk(t, ox, oy, u):
    rows = [
        "........hh........",
        "......hhHHhh......",
        "....hhHHHHHHhh....",
        "...hHHHHHHHHHHh...",
        "..hHHOOOOOOOOHHh..",
        "..hHOOOOOOOOOOHh..",
        "..hHOOEOOOOEOOHh..",
        "..hHOOEOOOOEOOHh..",
        "AAAHOOOOOOOOOOHAAA",
        "..bBBBBBBBBBBBBb..",
        "..RRRRRRRRRRRRRR..",
        "..bBBBBBBBRBBBBb..",
        ".bBBBBBBBBRBBBBBb.",
        ".bBBBBBBBRRRBBBBb.",
        "...OO.OO...OO.OO..",
    ]
    pal = {"h": t["hood_lo"], "H": t["hood"], "O": CLAWD, "E": EYE,
           "A": CLAWD, "B": t["habit"], "b": t["habit_lo"], "R": t["rope"]}
    out = []
    # halo floating above the cowl's peak
    halo = sprite(["...gggggg...", ".gG......Gg.", "..gggggggg.."], u, ox + 3 * u, oy - 4 * u,
                  {"g": t["gold"], "G": t["gold_hi"]})
    out.append(outlined(halo, t["outline"], 2))
    fig = sprite(rows, u, ox, oy, pal)
    # quill: nib on the book, feather leaning back over the hand
    fig += rects([(8, -1)], u, ox, oy, CLAWD)
    fig += rects([(3, -3), (2, -3), (1, -4), (0, -4), (-1, -5)], u, ox, oy, t["vellum"])
    fig += rects([(4, -3), (2, -4), (0, -5)], u, ox, oy, t["vellum_line"])
    fig += rects([(5, -2), (6, -2), (7, -2)], u, ox, oy, t["vellum_line"])
    fig += rects([(8, -2)], u, ox, oy, t["outline"])
    out.append(outlined(fig, t["fig_outline"]))
    return "".join(out)


def terminal_line(t, x, y, cell, cells_spec):
    """Pseudo-text as monospace character cells, ending with a cursor."""
    s = []
    cx = x
    for n in cells_spec:
        s.append(f'<rect x="{cx}" y="{y}" width="{n*cell - 3}" height="6" rx="1" fill="{t["ink_soft"]}" opacity="0.55"/>')
        cx += (n + 1) * cell
    return "".join(s), cx


def build(name):
    t = THEMES[name]
    s = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" '
         f'viewBox="0 0 {W} {H}" shape-rendering="crispEdges">']
    s.append('<title>claustro: Dead simple TUI to save Claude sessions</title>')
    # page with a double frame
    s.append(f'<rect x="8" y="8" width="{W-16}" height="{H-16}" fill="{t["frame"]}"/>')
    s.append(f'<rect x="12" y="12" width="{W-24}" height="{H-24}" fill="{t["page"]}"/>')
    s.append(f'<rect x="20" y="20" width="{W-40}" height="{H-40}" fill="none" stroke="{t["page_edge"]}" stroke-width="4"/>')

    # ruling: horizontal guides across the text column, red margin rule
    tx0, tx1 = 276, 924
    for y in range(64, 292, 26):
        s.append(f'<rect x="{tx0}" y="{y}" width="{tx1-tx0}" height="2" fill="{t["rule"]}"/>')
    s.append(f'<rect x="{tx1+8}" y="36" width="2" height="{H-72}" fill="{t["margin_rule"]}"/>')
    s.append(f'<rect x="{tx1+14}" y="36" width="2" height="{H-72}" fill="{t["margin_rule"]}"/>')

    # drop cap
    s.append(drop_cap(t, 44, 40, 8))

    # wordmark and tagline (P052, converted to paths)
    d, wm_w = text_path("P052-Bold.otf", "laustro", 166, 268, 194, track=2)
    s.append(f'<path d="{d}" fill="{t["ink"]}" shape-rendering="geometricPrecision"/>')
    d, tg_w = text_path("P052-Italic.otf", "Dead simple TUI to save Claude sessions", 30, 284, 242)
    s.append(f'<path d="{d}" fill="{t["tagline"]}" shape-rendering="geometricPrecision"/>')

    # terminal hint on the next ruled line: prompt, pseudo-text, block cursor
    y = 262
    d, pw = text_path("NimbusMonoPS-Bold.otf", ">", 22, 282, y + 10)
    s.append(f'<path d="{d}" fill="{t["verm"]}" shape-rendering="geometricPrecision"/>')
    body, cx = terminal_line(t, 308, y + 2, 11, [6, 2, 9, 4, 7])
    s.append(body)
    s.append(f'<rect x="{cx}" y="{y-6}" width="10" height="16" fill="{t["verm"]}"/>')

    # vine under the drop cap down to the floor
    s.append(border_vine(t, 48, 924, 286, 4, 240))

    # marginalia: lectern + monk Clawd, standing on a floor line
    floor = 284
    u = 10
    s.append(lectern(t, 954, floor - 16 * 6, 6))
    s.append(clawd_monk(t, 1066, floor - 15 * u, u))
    s.append(f'<rect x="950" y="{floor}" width="296" height="4" fill="{t["wood_lo"]}"/>')

    s.append("</svg>")
    path = os.path.join(OUT, f"banner-{name}.svg")
    with open(path, "w") as f:
        f.write("".join(s))
    return path, wm_w, tg_w


if __name__ == "__main__":
    for n in THEMES:
        print(build(n))
