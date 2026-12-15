import math, sys, os

OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.abspath(__file__))
W, H = 1280, 320

FONT = {  # 5 wide, rows 0-7, baseline row 6
 'a': (2, [".###.", "....#", ".####", "#...#", ".####"]),
 'c': (2, [".####", "#....", "#....", "#....", ".####"]),
 'd': (0, ["....#", "....#", ".####", "#...#", "#...#", "#...#", ".####"]),
 'e': (2, [".###.", "#...#", "#####", "#....", ".####"]),
 'i': (0, ["..#..", ".....", ".##..", "..#..", "..#..", "..#..", ".###."]),
 'l': (0, [".##..", "..#..", "..#..", "..#..", "..#..", "..#..", ".###."]),
 'm': (2, ["##.#.", "#.#.#", "#.#.#", "#.#.#", "#.#.#"]),
 'n': (2, ["####.", "#...#", "#...#", "#...#", "#...#"]),
 'o': (2, [".###.", "#...#", "#...#", "#...#", ".###."]),
 'p': (2, ["####.", "#...#", "#...#", "####.", "#....", "#...."]),
 'r': (2, ["#.##.", "##..#", "#....", "#....", "#...."]),
 's': (2, [".####", "#....", ".###.", "....#", "####."]),
 't': (0, [".#...", ".#...", "####.", ".#...", ".#...", ".#..#", "..##."]),
 'u': (2, ["#...#", "#...#", "#...#", "#...#", ".####"]),
 'x': (2, ["#...#", ".#.#.", "..#..", ".#.#.", "#...#"]),
 'z': (2, ["#####", "...#.", "..#..", ".#...", "#####"]),
 'v': (2, ["#...#", "#...#", "#...#", ".#.#.", "..#.."]),
 'D': (0, ["####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."]),
 'T': (0, ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."]),
 'U': (0, ["#...#"] * 6 + [".###."]),
 'I': (0, [".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###."]),
 'C': (0, [".####", "#....", "#....", "#....", "#....", "#....", ".####"]),
 '0': (0, [".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###."]),
 '1': (0, ["..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."]),
 '2': (0, [".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####"]),
 '3': (0, ["####.", "....#", "....#", ".###.", "....#", "....#", "####."]),
 ':': (2, [".....", "..#..", ".....", "..#..", "....."]),
 '*': (1, [".....", "#.#.#", ".###.", "#.#.#", "....."]),
 '$': (0, ["..#..", ".####", "#.#..", ".###.", "..#.#", "####.", "..#.."]),
 '>': (1, [".#...", "..#..", "...#.", "..#..", ".#..."]),
 '[': (0, [".###.", ".#...", ".#...", ".#...", ".#...", ".#...", ".###."]),
 ']': (0, [".###.", "...#.", "...#.", "...#.", "...#.", "...#.", ".###."]),
 '-': (3, [".....", "#####"]),
 ' ': (0, []),
}

def text(s, x, y, px, fill, adv=6):
    out = []
    cx = x
    for ch in s:
        top, rows = FONT[ch]
        for r, row in enumerate(rows):
            c = 0
            while c < 5:
                if row[c] == '#':
                    s0 = c
                    while c < 5 and row[c] == '#':
                        c += 1
                    out.append(f'<rect x="{cx+s0*px}" y="{y+(top+r)*px}" width="{(c-s0)*px}" height="{px}"/>')
                else:
                    c += 1
        cx += adv * px
    return f'<g fill="{fill}">' + ''.join(out) + '</g>', cx

def sprite(art, x, y, u, pal):
    out = []
    for r, row in enumerate(art):
        c = 0
        while c < len(row):
            ch = row[c]
            if ch in pal:
                s0 = c
                while c < len(row) and row[c] == ch:
                    c += 1
                out.append(f'<rect x="{x+s0*u}" y="{y+r*u}" width="{(c-s0)*u}" height="{u}" fill="{pal[ch]}"/>')
            else:
                c += 1
    return ''.join(out)

CLAWD = [
    ".......HHHHHH...........",
    ".....HHHHHHHHHH.........",
    "....HHHHHHHHHHHH........",
    "....HOOOOOOOOOOH........",
    "....HOOOOOOOOOOH........",
    "....HOOOEOOOOEOH........",
    "....HOOOEOOOOEOH...PPPPP",
    ".AAAHOOOOOOOOOOHAAAASkkS",
    ".AAAHOOOOOOOOOOHAAAASSSS",
    "....BBBBBBBBBBBB...pSkkS",
    "....RRRRRRRRRRRR...pSSSS",
    "....BBBBBBBRBBBB...pSkSS",
    "....BBBBBBBRBBBB...PPPPP",
    "....BBBBBBBRrBBB........",
    "....bBBBBBBBBBBb........",
    ".....L.L....L.L.........",
    ".....L.L....L.L.........",
]

def build(theme):
    dark = theme == 'dark'
    P = dict(
        text='#f3ede4' if dark else '#2b211b',
        tag='#a99b8c' if dark else '#6b5b4e',
        orange='#D97757',
        frame='#3a332c' if dark else '#2b241e',
        term='#16120f',
        stone='#bba98c' if dark else '#cdbb9e',
        stone_d='#988462' if dark else '#a8936f',
        floor_a='#8f7c60', floor_b='#7d6b52',
        pane='#15110e',
        line='#4a4138',
        shadow='#00000055' if dark else '#00000022',
    )
    s = []
    s.append(f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" shape-rendering="crispEdges">')
    s.append('<title>claustro: Dead simple TUI to save Claude sessions</title>')
    s.append('<style>@keyframes blink{0%,55%{opacity:1}56%,100%{opacity:0}}.cur{animation:blink 1.1s steps(1) infinite}</style>')

    tx, ty, tw, th = 28, 22, 648, 276
    s.append(f'<rect x="{tx+6}" y="{ty+8}" width="{tw}" height="{th}" fill="{P["shadow"]}"/>')
    s.append(f'<rect x="{tx}" y="{ty}" width="{tw}" height="{th}" fill="{P["frame"]}"/>')
    s.append(f'<rect x="{tx+4}" y="{ty+28}" width="{tw-8}" height="{th-32}" fill="{P["term"]}"/>')
    for i, col in enumerate(['#e0645a', '#e8b14a', '#6cc26a']):
        s.append(f'<rect x="{tx+14+i*18}" y="{ty+9}" width="10" height="10" fill="{col}"/>')
    t, _ = text('tmux - claustro', tx + 270, ty + 8, 2, '#b8aa98')
    s.append(t)

    wx0, wx1, wy0, wy1 = tx + 12, tx + tw - 12, ty + 40, ty + 226
    s.append(f'<rect x="{wx0}" y="{wy0}" width="{wx1-wx0}" height="{wy1-wy0}" fill="{P["stone"]}"/>')
    s.append(f'<rect x="{wx0}" y="{wy0}" width="{wx1-wx0}" height="6" fill="{P["stone_d"]}"/>')
    s.append(f'<rect x="{wx0}" y="{wy0+12}" width="{wx1-wx0}" height="3" fill="{P["stone_d"]}"/>')
    for yy in range(wy0 + 30, wy1, 24):
        s.append(f'<rect x="{wx0}" y="{yy}" width="{wx1-wx0}" height="2" fill="{P["stone_d"]}" opacity="0.35"/>')

    n, pil = 4, 18
    ow = (wx1 - wx0 - pil * (n + 1)) // n
    otop, obot = wy0 + 26, wy1
    r = ow // 2
    step = 6
    panes = []
    for i in range(n):
        ox = wx0 + pil + i * (ow + pil)
        panes.append(ox)
        for dy in range(0, r, step):
            yc = r - dy - step / 2
            hw = math.sqrt(max(r * r - yc * yc, 0))
            hw = int(round(hw / step)) * step
            s.append(f'<rect x="{ox + r - hw}" y="{otop+dy}" width="{2*hw}" height="{step}" fill="{P["pane"]}"/>')
        s.append(f'<rect x="{ox}" y="{otop + r}" width="{ow}" height="{obot - otop - r}" fill="{P["pane"]}"/>')
        s.append(f'<rect x="{ox + r - 6}" y="{otop - 12}" width="12" height="12" fill="{P["stone_d"]}"/>')
    for i in range(n + 1):
        px_ = wx0 + i * (ow + pil)
        s.append(f'<rect x="{px_-3}" y="{otop + r - 6}" width="{pil+6}" height="6" fill="{P["stone_d"]}"/>')
        s.append(f'<rect x="{px_-3}" y="{wy1 - 6}" width="{pil+6}" height="6" fill="{P["stone_d"]}"/>')

    def lines(ox, y0, widths, col):
        return ''.join(f'<rect x="{ox+14}" y="{y0+k*10}" width="{w}" height="4" fill="{col}"/>'
                       for k, w in enumerate(widths) if w)
    star = ["..#..", "#.#.#", ".###.", "#.#.#", "..#.."]
    ox = panes[0]
    s.append(sprite(star, ox + 14, otop + r + 4, 4, {'#': P['orange']}))
    s.append(lines(ox, otop + r + 34, [90, 70, 100, 56, 0, 80, 64], P['line']))
    ox = panes[1]
    s.append(sprite(star, ox + 14, otop + r + 4, 4, {'#': '#7a5a48'}))
    z1, _ = text('z', ox + 70, otop + r - 18, 3, '#9a8c7c')
    z2, _ = text('z', ox + 92, otop + r - 40, 2, '#9a8c7c')
    s.append(z1 + z2)
    s.append(lines(ox, otop + r + 34, [60, 96, 44, 0, 72, 88, 50], P['line']))
    ox = panes[2]
    ox = panes[3]
    rib = ["#####", "#####", "#####", "#####", "#####", "##.##", "#...#"]
    s.append(sprite(rib, ox + ow - 34, otop + r - 10, 4, {'#': P['orange']}))
    s.append(lines(ox, otop + r + 34, [84, 0, 64, 96, 40, 76, 0], P['line']))

    fy0, fy1 = wy1, ty + th - 26
    for k, xx in enumerate(range(wx0, wx1, 24)):
        for j, yy in enumerate(range(fy0, fy1, 12)):
            col = P['floor_a'] if (k + j) % 2 == 0 else P['floor_b']
            s.append(f'<rect x="{xx}" y="{yy}" width="{min(24, wx1-xx)}" height="{min(12, fy1-yy)}" fill="{col}"/>')

    sy = ty + th - 24
    s.append(f'<rect x="{tx+4}" y="{sy}" width="{tw-8}" height="20" fill="#2a241e"/>')
    s.append(f'<rect x="{tx+4}" y="{sy}" width="124" height="20" fill="{P["orange"]}"/>')
    t1, _ = text('[claustro]', tx + 10, sy + 3, 2, '#1a1410')
    t2, _ = text('0:claude 1:claude* 2:claude-', tx + 140, sy + 3, 2, '#c9bba8')
    s.append(t1 + t2)

    u = 7
    chh = len(CLAWD) * u
    cx = panes[2] + r - 10 * u
    cy = fy1 - chh - 6
    pal = {
        'H': '#7a5236', 'O': P['orange'], 'E': '#1a1410', 'A': P['orange'],
        'B': '#6a4a31', 'b': '#56391f', 'R': '#e3c88e', 'r': '#e3c88e',
        'L': P['orange'], 'S': '#f1e6cc', 'P': '#a07a4a', 'p': '#a07a4a', 'k': '#6b5b4e',
    }
    s.append(f'<rect x="{cx+3*u}" y="{cy+chh-u//2}" width="{14*u}" height="{u//2+2}" fill="#00000040"/>')
    s.append(sprite(CLAWD, cx, cy, u, pal))

    X = 708
    q = 9
    wm, _ = text('claustro', X + q, 66, q, P['text'], adv=7)
    wm2, endx = text('claustro', X, 66, q, P['text'], adv=7)
    s.append(wm + wm2)
    s.append(f'<rect class="cur" x="{endx+q}" y="{66+2*q}" width="{5*q}" height="{5*q}" fill="{P["orange"]}"/>')
    s.append(f'<rect x="{X}" y="160" width="{endx-X+6*q}" height="4" fill="{P["orange"]}"/>')
    l1, _ = text('Dead simple TUI to save', X, 186, 3, P['tag'])
    l2, _ = text('Claude sessions', X, 216, 3, P['tag'])
    s.append(l1 + l2)
    s.append('</svg>')
    return '\n'.join(s)

os.makedirs(OUT, exist_ok=True)
for th in ('light', 'dark'):
    with open(f'{OUT}/banner-{th}.svg', 'w') as f:
        f.write(build(th))
