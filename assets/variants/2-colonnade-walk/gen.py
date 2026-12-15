import sys, os
OUT = os.path.dirname(os.path.abspath(__file__)) + "/"
W, H = 1280, 320
P = 8

FONT = {
'c':[".....",".....",".###.","#....","#....","#....",".###."],
'l':["##.",".#.",".#.",".#.",".#.",".#.","###"],
'a':[".....",".....",".###.","....#",".####","#...#",".####"],
'u':[".....",".....","#...#","#...#","#...#","#..##",".##.#"],
's':[".....",".....",".####","#....",".###.","....#","####."],
't':[".#..",".#..","####",".#..",".#..",".#..","..##"],
'r':[".....",".....","#.##.","##..#","#....","#....","#...."],
'o':[".....",".....",".###.","#...#","#...#","#...#",".###."],
'D':["####.","#...#","#...#","#...#","#...#","#...#","####."],
'e':[".....",".....",".###.","#...#","#####","#....",".###."],
'd':["....#","....#",".####","#...#","#...#","#...#",".####"],
'i':[".#.","...","##.",".#.",".#.",".#.","###"],
'm':[".....",".....","##.#.","#.#.#","#.#.#","#.#.#","#...#"],
'p':[".....",".....","####.","#...#","#...#","#...#","####.","#....","#...."],
'T':["#####","..#..","..#..","..#..","..#..","..#..","..#.."],
'U':["#...#","#...#","#...#","#...#","#...#","#...#",".###."],
'I':["###",".#.",".#.",".#.",".#.",".#.","###"],
'v':[".....",".....","#...#","#...#","#...#",".#.#.","..#.."],
'C':[".###.","#...#","#....","#....","#....","#...#",".###."],
'n':[".....",".....","#.##.","##..#","#...#","#...#","#...#"],
' ':["..","..",".."],
}

def text_rects(s, px, gap=1):
    out = []; x = 0
    for ch in s:
        g = FONT[ch]
        for r, row in enumerate(g):
            c = 0
            while c < len(row):
                if row[c] == '#':
                    c2 = c
                    while c2 < len(row) and row[c2] == '#': c2 += 1
                    out.append((x + c*px, r*px, (c2-c)*px, px)); c = c2
                else: c += 1
        x += (len(g[0]) + gap) * px
    return out, x - gap*px

def rects_svg(rs, fill):
    return "".join(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}"/>' for x,y,w,h in rs)

def grid_svg(rows, cmap, x0, y0, px):
    out = []
    for r, row in enumerate(rows):
        c = 0
        while c < len(row):
            ch = row[c]
            if ch in cmap:
                c2 = c
                while c2 < len(row) and row[c2] == ch: c2 += 1
                out.append(f'<rect x="{x0+c*px}" y="{y0+r*px}" width="{(c2-c)*px}" height="{px}" fill="{cmap[ch]}"/>')
                c = c2
            else: c += 1
    return "".join(out)

# Clawd the monk: hood (H/h), orange face (O), eyes (E), habit (B/b), rope (R),
# stub arms (A), book under the right arm (K cover, P pages, G clasp), legs (L).
CLAWD = [
 "....HHHHHHHHHH.......",
 "...HhhhhhhhhhhH......",
 "..HhOOOOOOOOOOhH.....",
 "..HOOOEOOOOEOOOH.....",
 "..HOOOEOOOOEOOOH.....",
 "..HOOOOOOOOOOOOHKKKP.",
 "AAHBBBBBBBBBBBBHKKKP.",
 "AABBBBBBBBBBBBBAAAKP.",
 "..BRRRRRRRRRRRRBKGKP.",
 "..BBBBBBBBRBBBBBKKKP.",
 "..BBBBBBBBRBBBBBPPP..",
 "..bbbbbbbbbbbbbb.....",
]
LEGS_A = ["....L.L....L.L......", "....L.L....L.L......"]
LEGS_B = ["....L.L....L.L......", "......L......L......"]

THEMES = {
 'light': dict(
   card="#F6EFE4", border="#E2D3BE", ink="#3A2A1F", shadow="#D97757", sub="#6E5646",
   sky="#DCEBEC", hill="#B9D2A6", bush="#8DB57A", bushd="#6E9A5E",
   wall="#E6D6BF", walld="#D2BEA2", wallh="#F1E5D2", roof="#B5653F", roofd="#934E30",
   floor1="#D9C6AA", floor2="#CBB494", floorl="#BFA684",
   H="#4E3020", h="#6E4529", O="#D97757", E="#1E1410", B="#7A4E30", b="#5C3A24",
   R="#E2C27E", G="#E8B64C", K="#2F5D62", Pp="#F4EAD5", A="#D97757", L="#C4623F", star=None),
 'dark': dict(
   card="#17130F", border="#3A2E25", ink="#F3E7D6", shadow="#D97757", sub="#C2AE98",
   sky="#16233A", hill="#22392C", bush="#2E4D36", bushd="#233D2A",
   wall="#3E3229", walld="#30261F", wallh="#4E4034", roof="#7E4229", roofd="#62321F",
   floor1="#2C231D", floor2="#362B23", floorl="#241C17",
   H="#3A2418", h="#5A3824", O="#D97757", E="#1A110D", B="#6A432A", b="#4C301F",
   R="#D8B672", G="#E8B64C", K="#3F7A80", Pp="#EADDC4", A="#D97757", L="#C4623F", star="#F3E7D6"),
}

def build(name):
    t = THEMES[name]
    SX, SY, SW, SH = 24, 24, 512, 272
    floor_y = 26*P
    s = []
    s.append(f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" shape-rendering="crispEdges" role="img" aria-label="claustro: Dead simple TUI to save Claude sessions">')
    s.append("""<style>
.far{animation:far 16s linear infinite}
.mid{animation:mid 4s linear infinite}
.near{animation:near .5s linear infinite}
.fa{animation:fa .5s steps(1,end) infinite}
.fb{opacity:0;animation:fb .5s steps(1,end) infinite}
.bob{animation:bob .5s steps(1,end) infinite}
@keyframes far{to{transform:translateX(-128px)}}
@keyframes mid{to{transform:translateX(-128px)}}
@keyframes near{to{transform:translateX(-32px)}}
@keyframes fa{50%{opacity:0}}
@keyframes fb{50%{opacity:1}}
@keyframes bob{50%{transform:translateY(-5px)}}
@media (prefers-reduced-motion:reduce){.far,.mid,.near,.fa,.fb,.bob{animation:none}}
</style>""")
    s.append(f'<defs><clipPath id="sc"><rect x="{SX}" y="{SY}" width="{SW}" height="{SH}"/></clipPath></defs>')
    s.append(f'<rect x="4" y="4" width="{W-8}" height="{H-8}" fill="{t["card"]}" stroke="{t["border"]}" stroke-width="2"/>')
    s.append(f'<g clip-path="url(#sc)"><g transform="translate({SX},{SY})">')
    s.append(f'<rect width="{SW}" height="{floor_y}" fill="{t["sky"]}"/>')
    if t['star']:
        for (x,y) in [(40,64),(150,80),(232,56),(330,96),(420,72),(470,104),(96,112),(280,128)]:
            s.append(f'<rect x="{x}" y="{y}" width="4" height="4" fill="{t["star"]}" opacity=".7"/>')
        moon = [".MMM.","MMM..","MM...","MMM..",".MMM."]
        s.append(grid_svg(moon, {'M':'#EADDC4'}, 64, 72, 6))
    g = []
    for k in range(-1, SW//128 + 3):
        x = k*128
        g.append(f'<rect x="{x}" y="{floor_y-64}" width="128" height="64" fill="{t["hill"]}"/>')
        for (bx,bw,bh) in [(8,40,24),(56,24,16),(88,32,32)]:
            g.append(f'<rect x="{x+bx}" y="{floor_y-64-bh}" width="{bw}" height="{bh+8}" fill="{t["bush"]}"/>')
            g.append(f'<rect x="{x+bx+8}" y="{floor_y-64-bh-8}" width="{bw-16}" height="8" fill="{t["bush"]}"/>')
            g.append(f'<rect x="{x+bx+bw-8}" y="{floor_y-64-bh}" width="8" height="{bh+8}" fill="{t["bushd"]}"/>')
    s.append('<g class="far">' + "".join(g) + '</g>')
    a = []
    for k in range(-1, SW//128 + 3):
        x = k*128
        u = lambda c: x + c*P
        R = lambda c, row, w, h, col: a.append(f'<rect x="{u(c)}" y="{row*P}" width="{w*P}" height="{h*P}" fill="{t[col]}"/>')
        R(0,0,16,2,'roof'); R(0,2,16,1,'roofd')
        for c in range(0,16,2): R(c,0,1,2,'roofd')
        R(0,3,16,2,'wall')
        for row,n in {5:4,6:2,7:1}.items():
            R(3,row,n,1,'wall'); R(16-n,row,n,1,'wall')
        R(7,4,5,1,'walld'); R(5,5,2,1,'walld'); R(12,5,2,1,'walld'); R(4,6,1,1,'walld'); R(14,6,1,1,'walld')
        a.append(f'<rect x="{u(0)}" y="{3*P}" width="{3*P}" height="{floor_y-3*P}" fill="{t["wall"]}"/>')
        a.append(f'<rect x="{u(0)}" y="{8*P}" width="{P}" height="{floor_y-8*P}" fill="{t["wallh"]}"/>')
        a.append(f'<rect x="{u(2)}" y="{8*P}" width="{P}" height="{floor_y-8*P}" fill="{t["walld"]}"/>')
        R(-1,7,5,1,'walld')
        R(3,22,13,1,'walld'); R(3,23,13,3,'wall')
    s.append('<g class="mid">' + "".join(a) + '</g>')
    s.append(f'<rect x="0" y="{floor_y}" width="{SW}" height="{SH-floor_y}" fill="{t["floor1"]}"/>')
    s.append(f'<rect x="0" y="{floor_y}" width="{SW}" height="{P}" fill="{t["floorl"]}"/>')
    f = []
    for k in range(-1, SW//32 + 3):
        x = k*32
        for r in range(1, 8, 2):
            off = 0 if (r//2) % 2 == 0 else 16
            f.append(f'<rect x="{x+off}" y="{floor_y+r*P}" width="16" height="{P*2 if r<7 else P}" fill="{t["floor2"]}"/>')
    s.append('<g class="near">' + "".join(f) + '</g>')
    CP = 10
    cx, cy = 170, floor_y + 44 - 14*CP
    cmap = {k: t[k] for k in "HhOEBbRKALG"}; cmap['P'] = t['Pp']
    s.append(f'<rect x="{cx+3*CP}" y="{cy+14*CP}" width="{12*CP}" height="4" fill="#000" opacity=".15"/>')
    s.append('<g class="bob">' + grid_svg(CLAWD, cmap, cx, cy, CP) + '</g>')
    s.append('<g class="fa">' + grid_svg(LEGS_A, cmap, cx, cy + 12*CP, CP) + '</g>')
    s.append('<g class="fb">' + grid_svg(LEGS_B, cmap, cx, cy + 12*CP, CP) + '</g>')
    s.append('</g></g>')
    s.append(f'<rect x="{SX}" y="{SY}" width="{SW}" height="{SH}" fill="none" stroke="{t["border"]}" stroke-width="2"/>')
    tx = SX + SW + 64
    px = 12
    rs, tw = text_rects("claustro", px)
    wy = 82
    s.append(rects_svg([(x+tx+px//2, y+wy+px//2, w, h) for x,y,w,h in rs], t['shadow']))
    s.append(rects_svg([(x+tx, y+wy, w, h) for x,y,w,h in rs], t['ink']))
    rs2, tw2 = text_rects("Dead simple TUI to save Claude sessions", 3)
    s.append(rects_svg([(x+tx, y+wy+7*px+44, w, h) for x,y,w,h in rs2], t['sub']))
    s.append('</svg>')
    open(OUT + f"banner-{name}.svg", "w").write("".join(s))

for n in THEMES: build(n)
