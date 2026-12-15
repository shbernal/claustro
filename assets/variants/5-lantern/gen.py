import sys, math, os
OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.abspath(__file__))

FONT = {
'c':[".....",".....",".###.","#....","#....","#....",".###."],
'l':[".##..","..#..","..#..","..#..","..#..","..#..",".###."],
'a':[".....",".....",".###.","....#",".####","#...#",".####"],
'u':[".....",".....","#...#","#...#","#...#","#..##",".##.#"],
's':[".....",".....",".####","#....",".###.","....#","####."],
't':[".#...",".#...","####.",".#...",".#...",".#..#","..##."],
'r':[".....",".....","#.##.","##..#","#....","#....","#...."],
'o':[".....",".....",".###.","#...#","#...#","#...#",".###."],
'e':[".....",".....",".###.","#...#","#####","#....",".###."],
'd':["....#","....#",".####","#...#","#...#","#...#",".####"],
'i':["..#..",".....",".##..","..#..","..#..","..#..",".###."],
'm':[".....",".....","##.#.","#.#.#","#.#.#","#.#.#","#.#.#"],
'p':[".....",".....","####.","#...#","#...#","#...#","####.","#....","#...."],
'v':[".....",".....","#...#","#...#","#...#",".#.#.","..#.."],
'n':[".....",".....","#.##.","##..#","#...#","#...#","#...#"],
'D':["####.","#...#","#...#","#...#","#...#","#...#","####."],
'T':["#####","..#..","..#..","..#..","..#..","..#..","..#.."],
'U':["#...#","#...#","#...#","#...#","#...#","#...#",".###."],
'I':[".###.","..#..","..#..","..#..","..#..","..#..",".###."],
'C':[".###.","#...#","#....","#....","#....","#...#",".###."],
}

def text(s, x, y, sc, fill, gap=1, space=3, bold=False):
    out = []
    cx = x
    for ch in s:
        if ch == ' ':
            cx += space * sc
            continue
        g = FONT[ch]
        if bold:
            g = [''.join('#' if (row + '.')[i] == '#' or (i > 0 and row[i-1] == '#') else '.'
                         for i in range(len(row) + 1)) for row in g]
        for r, row in enumerate(g):
            c = 0
            while c < len(row):
                if row[c] == '#':
                    c0 = c
                    while c < len(row) and row[c] == '#':
                        c += 1
                    out.append(f'<rect x="{cx+c0*sc}" y="{y+r*sc}" width="{(c-c0)*sc}" height="{sc}"/>')
                else:
                    c += 1
        w = len(g[0]) if ch in 'il' else max(i for row in g for i, v in enumerate(row) if v == '#') + 1
        cx += (w + gap) * sc
    return f'<g fill="{fill}">' + ''.join(out) + '</g>', cx - gap * sc - x

def sprite(rows, x, y, sc, pal):
    out = []
    for r, row in enumerate(rows):
        c = 0
        while c < len(row):
            k = row[c]
            if k in pal:
                c0 = c
                while c < len(row) and row[c] == k:
                    c += 1
                out.append(f'<rect x="{x+c0*sc}" y="{y+r*sc}" width="{(c-c0)*sc}" height="{sc}" fill="{pal[k]}"/>')
            else:
                c += 1
    return ''.join(out)

# Monk Clawd walking right: O orange, E eye, H habit/hood, h habit fold, R rope belt
MONK = [
"....HHHHHHH.....",
"...HHHHHHHHH....",
"..HHOOOOOOOHH...",
"..HOOOOOOOOOH...",
"..HOOEOOOEOOH...",
"..HOOEOOOEOOH...",
"..HOOOOOOOOOH...",
"..HHHHHHHHHHH...",
".OHHHHHHHHHHHO..",
".OHHHHHHHHHHHO..",
"..RRRRRRRRRRR...",
"..HHHHhHHHHHH...",
"..HHHHhHHHHHH...",
"..hHHHhHHHHHh...",
"...O.O...O.O....",
"...O.O...O.O....",
]

def build(mode):
    dark = mode == 'dark'
    P = dict(
        card   = '#11161e' if dark else '#fbf7f0',
        stroke = '#232a35' if dark else '#ece3d4',
        sky0   = '#1b2540' if dark else '#fcd9b8',
        sky1   = '#2e2f52' if dark else '#fdf1e2',
        stone  = '#2a2f3b' if dark else '#e4d8c6',
        stone2 = '#1c212b' if dark else '#d6c6af',
        floor  = '#2a2f3b' if dark else '#ddd0bc',
        ink    = '#f0e6d8' if dark else '#2b2420',
        sub    = '#8b94a3' if dark else '#7a6d62',
        orange = '#D97757',
        habit  = '#6b4a35',
        habit2 = '#55392a',
        rope   = '#d9b77e',
        eye    = '#1a1210',
        glow   = '#ffcf7a',
        moon   = '#f3e9c9' if dark else '#f2a65a',
        lantern= '#3a2c22' if dark else '#2b2420',
    )
    W, H = 1280, 320
    s = []
    s.append(f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" shape-rendering="crispEdges" role="img" aria-label="claustro: Dead simple TUI to save Claude sessions">')
    s.append('<title>claustro</title>')
    s.append(f'''<defs>
<linearGradient id="sky" gradientUnits="userSpaceOnUse" x1="0" y1="50" x2="0" y2="262"><stop offset="0" stop-color="{P['sky0']}"/><stop offset="1" stop-color="{P['sky1']}"/></linearGradient>
<radialGradient id="glow"><stop offset="0" stop-color="{P['glow']}" stop-opacity="{0.55 if dark else 0.4}"/><stop offset="0.45" stop-color="{P['glow']}" stop-opacity="{0.18 if dark else 0.12}"/><stop offset="1" stop-color="{P['glow']}" stop-opacity="0"/></radialGradient>
<clipPath id="card"><rect width="{W}" height="{H}" rx="20"/></clipPath>
</defs>
<style>
.flk{{animation:flk 3.2s ease-in-out infinite}}
.fl{{animation:fl 1.6s steps(2) infinite}}
.cur{{animation:cur 1.2s steps(1) infinite}}
@keyframes flk{{0%,100%{{opacity:1}}30%{{opacity:.8}}55%{{opacity:.95}}75%{{opacity:.75}}}}
@keyframes fl{{0%,100%{{opacity:1}}50%{{opacity:.7}}}}
@keyframes cur{{0%,100%{{opacity:1}}50%{{opacity:0}}}}
@media (prefers-reduced-motion:reduce){{.flk,.fl,.cur{{animation:none}}}}
</style>''')
    s.append(f'<rect x="0.5" y="0.5" width="{W-1}" height="{H-1}" rx="20" fill="{P["card"]}" stroke="{P["stroke"]}" shape-rendering="geometricPrecision"/>')
    s.append('<g clip-path="url(#card)">')

    floor = 262
    # cloister arch: stepped round arch, opening shows the sky
    ax, aw, atop, u = 96, 168, 62, 6
    r = aw // 2
    cxa = ax + r
    def arch(R, top, bottom):
        out = []
        for yy in range(0, R, u):
            dy = R - yy - u / 2
            half = round(math.sqrt(max(R * R - dy * dy, 0)) / u) * u
            out.append(f'<rect x="{cxa-half}" y="{top+yy}" width="{2*half}" height="{u}"/>')
        out.append(f'<rect x="{cxa-R}" y="{top+R}" width="{2*R}" height="{bottom-top-R}"/>')
        return ''.join(out)
    s.append(f'<g fill="{P["stone"]}">' + arch(r + 12, atop - 12, floor) + '</g>')
    s.append('<g fill="url(#sky)">' + arch(r, atop, floor) + '</g>')
    s.append(f'<rect x="{ax-18}" y="{atop+r-6}" width="24" height="6" fill="{P["stone2"]}"/>')
    s.append(f'<rect x="{ax+aw-6}" y="{atop+r-6}" width="24" height="6" fill="{P["stone2"]}"/>')
    if dark:
        for (x, y) in [(128, 120), (214, 96), (236, 150), (150, 176), (200, 132), (118, 206)]:
            s.append(f'<rect x="{x}" y="{y}" width="3" height="3" fill="#cfd6e6" opacity="0.7"/>')
        s.append(sprite(["..MMM.", ".MM...", "MM....", "MM....", "MM....", ".MM...", "..MMM."], 176, 92, 4, {'M': P['moon']}))
    else:
        s.append(sprite(["..SSS..", ".SSSSS.", "SSSSSSS", "SSSSSSS", "SSSSSSS", ".SSSSS.", "..SSS.."], 196, 150, 5, {'S': P['moon']}))
        for (x, y, w) in [(118, 120, 30), (128, 126, 42), (206, 104, 24)]:
            s.append(f'<rect x="{x}" y="{y}" width="{w}" height="3" fill="#ffffff" opacity="0.85"/>')
    # garden hedge through the arch
    s.append(f'<rect x="{ax}" y="{floor-18}" width="{aw}" height="18" fill="{P["stone2"]}"/>')
    s.append(f'<rect x="56" y="{floor}" width="520" height="3" fill="{P["floor"]}"/>')

    # niche of saved sessions
    nx, ny, nw, nh = 440, 128, 108, 104
    nr = nw // 2
    nich = []
    for yy in range(0, 24, 4):
        dy = 24 - yy - 2
        half = round(nr * math.sqrt(max(1 - (dy / 24) ** 2, 0)) / 4) * 4
        nich.append(f'<rect x="{nx+nr-half}" y="{ny+yy}" width="{2*half}" height="4"/>')
    nich.append(f'<rect x="{nx}" y="{ny+24}" width="{nw}" height="{nh-24}"/>')
    s.append(f'<g fill="{P["stone"]}">' + ''.join(nich) + '</g>')
    s.append(f'<rect x="{nx-6}" y="{ny+nh}" width="{nw+12}" height="6" fill="{P["stone2"]}"/>')
    s.append(f'<rect x="{nx}" y="{ny+60}" width="{nw}" height="4" fill="{P["stone2"]}"/>')
    books_top = [(10, 30, '#8a5a44'), (8, 26, P['orange']), (12, 32, '#4f6b6a'), (8, 24, '#b08a5a'), (10, 30, '#6d5a7a'), (8, 28, '#8a5a44')]
    books_bot = [(12, 34, '#4f6b6a'), (8, 28, '#b08a5a'), (10, 32, P['orange']), (10, 26, '#6d5a7a'), (8, 30, '#8a5a44')]
    def shelf(books, base, x):
        out = []
        for (w, h, c) in books:
            out.append(f'<rect x="{x}" y="{base-h}" width="{w}" height="{h}" fill="{c}"/>')
            out.append(f'<rect x="{x+2}" y="{base-h+6}" width="{w-4}" height="3" fill="{P["card"]}" opacity="0.75"/>')
            x += w + 2
        return ''.join(out), x
    o, xend = shelf(books_top, ny + 60, nx + 12)
    s.append(o)
    s.append(f'<g transform="rotate(14 {xend+4} {ny+60})"><rect x="{xend+2}" y="{ny+60-26}" width="8" height="26" fill="#b08a5a"/></g>')
    s.append(shelf(books_bot, ny + nh, nx + 14)[0])

    # monk Clawd with lantern
    sc = 6
    mx = 300
    my = floor - len(MONK) * sc
    hx = mx + 13 * sc + 1
    hy = my + 10 * sc
    lx, ly = hx - 6, hy + 14
    s.append(f'<circle class="flk" cx="{lx+9}" cy="{ly+12}" r="100" fill="url(#glow)" shape-rendering="geometricPrecision"/>')
    s.append(f'<rect x="{mx+12}" y="{floor}" width="{11*sc}" height="3" fill="{P["stone2"]}" opacity="0.8"/>')
    s.append(sprite(MONK, mx, my, sc, {'O': P['orange'], 'E': P['eye'], 'H': P['habit'], 'h': P['habit2'], 'R': P['rope']}))
    s.append(f'<rect x="{hx+2}" y="{hy}" width="3" height="14" fill="{P["lantern"]}"/>')
    s.append(sprite([".FFFF.", "FFFFFF", "F#GG#F", "F#gG#F", "F#GG#F", "FFFFFF", ".F..F."],
                    lx, ly, 3, {'F': P['lantern'], 'G': P['glow'], 'g': '#fff2c4', '#': '#f2a65a'}))
    s.append(f'<rect class="fl" x="{lx+6}" y="{ly+6}" width="6" height="9" fill="#fff6d8"/>')

    # wordmark, tagline, cursor accent
    wx, wy, ws = 640, 100, 9
    wm, ww = text('claustro', wx, wy, ws, P['ink'], bold=True)
    s.append(wm)
    s.append(text('Dead simple TUI to save Claude sessions', wx + 2, 198, 2, P['sub'])[0])
    s.append(f'<rect class="cur" x="{wx+ww+16}" y="{wy+2*ws}" width="{2*ws}" height="{5*ws}" fill="{P["orange"]}"/>')

    s.append('</g></svg>')
    return '\n'.join(s)

for m in ('light', 'dark'):
    open(f'{OUT}/banner-{m}.svg', 'w').write(build(m))
