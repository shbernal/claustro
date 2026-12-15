import math, sys, os
OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.abspath(__file__))
W, H = 1280, 320
U = 8  # scene pixel

FONT = {
'a':[".....",".....",".###.","....#",".####","#...#",".####"],
'c':[".....",".....",".####","#....","#....","#....",".####"],
'd':["....#","....#",".####","#...#","#...#","#...#",".####"],
'e':[".....",".....",".###.","#...#","#####","#....",".###."],
'i':[".#.","...","##.",".#.",".#.",".#.","###"],
'l':["##.",".#.",".#.",".#.",".#.",".#.","###"],
'm':[".....",".....","##.#.","#.#.#","#.#.#","#.#.#","#.#.#"],
'n':[".....",".....","####.","#...#","#...#","#...#","#...#"],
'o':[".....",".....",".###.","#...#","#...#","#...#",".###."],
'p':[".....",".....","####.","#...#","#...#","#...#","####.","#....","#...."],
'r':[".....",".....","#.##.","##..#","#....","#....","#...."],
's':[".....",".....",".####","#....",".###.","....#","####."],
't':[".#..",".#..","####",".#..",".#..",".#..","..##"],
'u':[".....",".....","#...#","#...#","#...#","#...#",".####"],
'v':[".....",".....","#...#","#...#","#...#",".#.#.","..#.."],
'D':["####.","#...#","#...#","#...#","#...#","#...#","####."],
'T':["#####","..#..","..#..","..#..","..#..","..#..","..#.."],
'U':["#...#","#...#","#...#","#...#","#...#","#...#",".###."],
'I':["###",".#.",".#.",".#.",".#.",".#.","###"],
'C':[".###.","#...#","#....","#....","#....","#...#",".###."],
' ':["..","..","..","..","..","..",".."],
}

def text_cells(s):
    cells, x = [], 0
    for ch in s:
        g = FONT[ch]
        for y,row in enumerate(g):
            for i,c in enumerate(row):
                if c=='#': cells.append((x+i,y))
        x += len(g[0]) + 1
    return cells, x-1

def runs(cells, s, ox, oy, sy=None):
    sy = sy or s
    rows = {}
    for x,y in cells: rows.setdefault(y,set()).add(x)
    out=[]
    for y,xs in rows.items():
        xs=sorted(xs); i=0
        while i<len(xs):
            j=i
            while j+1<len(xs) and xs[j+1]==xs[j]+1: j+=1
            out.append(f'<rect x="{ox+xs[i]*s:g}" y="{oy+y*sy:g}" width="{(j-i+1)*s:g}" height="{sy:g}"/>')
            i=j+1
    return ''.join(out)

class Grid:
    def __init__(s): s.c={}
    def put(s,x,y,col):
        s.c[(x,y)]=col
    def rect(s,x0,y0,x1,y1,col):
        for y in range(y0,y1):
            for x in range(x0,x1): s.c[(x,y)]=col
    def svg(s, ox, oy, u):
        by={}
        for (x,y),col in s.c.items():
            if col: by.setdefault(col,[]).append((x,y))
        return ''.join(f'<g fill="{col}">{runs(cs,u,ox,oy)}</g>' for col,cs in by.items())

def build(theme):
    P = PAL[theme]
    out=[f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" shape-rendering="crispEdges">']
    out.append('''<style>
.eyes{transform-box:fill-box;transform-origin:center;animation:blink 6s infinite}
.flame{animation:flick 1.6s steps(2) infinite}
.star{animation:tw 4s steps(2) infinite}
.star.b{animation-delay:-2s}
@keyframes blink{0%,94%,100%{transform:scaleY(1)}96%{transform:scaleY(.15)}}
@keyframes flick{0%,100%{opacity:1}50%{opacity:.75}}
@keyframes tw{0%,100%{opacity:1}50%{opacity:.35}}
@media (prefers-reduced-motion:reduce){.eyes,.flame,.star{animation:none}}
</style>''')
    out.append(f'<defs><clipPath id="r"><rect width="{W}" height="{H}" rx="16"/></clipPath></defs>')
    out.append(f'<g clip-path="url(#r)"><rect width="{W}" height="{H}" fill="{P["bg"]}"/>')
    # ---------- scene grid (units of 8px), 0..SW wide, 0..40 tall
    SW=75; FLOOR=31
    g=Grid()
    g.rect(0,0,SW,FLOOR,P['wall'])
    # roof tiles
    g.rect(0,0,SW,2,P['roof']); 
    for x in range(0,SW,3): g.put(x,1,P['roofd'])
    g.rect(0,2,SW,3,P['roofd'])
    g.rect(0,5,SW,6,P['shade'])  # cornice
    period=18; ow=14; rad=7; top=8+rad
    for k in range(-1,6):
        x0=2+k*period+2
        cx=x0+ow/2
        for x in range(x0,x0+ow):
            if x<0 or x>=SW: continue
            dx=abs(x+0.5-cx)
            ytop=int(round(top-math.sqrt(max(rad*rad-dx*dx,0))))
            for y in range(ytop,FLOOR):
                # garden view
                if y>=FLOOR-4: col=P['hedge'] if (x+y)%5 else P['hedged']
                elif y>=FLOOR-6: col=P['hedge'] if (x*7)%5<3 else P['sky2']
                else: col=P['sky'] if y<top+4 else P['sky2']
                g.put(x,y,col)
            # arch rim shading
            g.put(x,ytop-1,P['shade'])
        # cypress in each opening
        tx=int(cx)+ (3 if k%2 else -4)
        for i,(y0,wd) in enumerate([(FLOOR-14,1),(FLOOR-13,2),(FLOOR-11,3),(FLOOR-8,3),(FLOOR-5,3)]):
            pass
        for y in range(FLOOR-14,FLOOR-3):
            hw = 0 if y<FLOOR-12 else 1
            for x in range(tx-hw,tx+hw+1):
                if x0<=x<x0+ow and 0<=x<SW: g.put(x,y,P['tree'])
        # columns: capital and base
        c0=x0+ow
        for x in range(c0,c0+4):
            if 0<=x<SW:
                for y in range(top,FLOOR): g.put(x,y,P['col'])
                g.put(x,top-1,P['col'])
        if 0<=c0+3<SW:
            for y in range(top,FLOOR): g.put(c0+3,y,P['cold'])
        for x in range(c0-1,c0+5):
            if 0<=x<SW:
                g.put(x,top-1,P['cap']); g.put(x,top,P['cap']); g.put(x,FLOOR-1,P['cap'])
    # stars at night
    stars=[]
    if theme=='dark':
        stars=[(8,12),(13,18),(27,13),(43,11),(48,17),(63,12),(68,19),(31,19)]
    # floor
    for y in range(FLOOR,40):
        for x in range(SW):
            g.put(x,y,P['floor'] if ((x//4)+(y-FLOOR)//2)%2 else P['floor2'])
    g.rect(0,FLOOR,SW,FLOOR+1,P['shade'])
    # light patches on floor through arches
    out.append(g.svg(0,0,U))
    if stars:
        for i,(x,y) in enumerate(stars):
            out.append(f'<rect class="star{" b" if i%2 else ""}" x="{x*U+2}" y="{y*U+2}" width="4" height="4" fill="{P["star"]}"/>')
    # fade scene into text panel
    out.append(f'<defs><linearGradient id="f" x1="0" x2="1"><stop offset="0" stop-color="{P["bg"]}" stop-opacity="0"/><stop offset="1" stop-color="{P["bg"]}"/></linearGradient></defs>')
    out.append(f'<rect x="{SW*U-170}" y="0" width="170" height="{H}" fill="url(#f)" shape-rendering="auto"/>')
    out.append(f'<rect x="{SW*U}" y="0" width="{W-SW*U}" height="{H}" fill="{P["bg"]}"/>')
    # ---------- Clawd sprite
    S = '''
........HHHHHHHHH...........................
......HHHHHHHHHHHHH.........................
.....HHHOOOOOOOOOHHH........................
.....HHOOOOOOOOOOOHH........................
.....HHOOOOOOOOOOOHH........................
.....HHOOOEOOOOEOOHH........................
.....HHOOOEOOOOEOOHH........................
.....HHOOOOOOOOOOOHH........................
....hHHHHHHHHHHHHHHHh.......................
...hhhhhhhhhhhhhhhhhhh......................
...hhhhhhhhhhhhhhhhhhh......................
...hRRRRRRRRRRRRRRRRRh......................
..WWhhhhhhhhhhhRhhhhhhOO....................
OOWWPPPPPPPPPPPPPPPPPhOOPPPPPPPpp...........
OOWWPLLLL.LLLLLL.LLL.LOOLL.LLLPpp...........
OOWWPPPPPPPPPPPPPPPPPPPPPPPPPPPPpp..........
OOWWPLLL.LLLLL.LLLLLLL.LLL.LLLLPpp..........
..WWPPPPPPPPPPPPPPPPPPPPPPPPPPPPPp..........
..WWhhhhhhhhhhhhhhhhhhh.....PPLLLP..........
...shhhhhhhhhhhhhhhhhhs.....PPPPPP..........
....BBOBOBBBBBBBOBOBBB......PLLLLP..........
....BBOBOBBBBBBBOBOBBB......PPPPPP..........
....bbbbbbbbbbbbbbbbbb......PLLLPPpPPPPPPPWWW
....bbbbbbbbbbbbbbbbbb......PPPPPPPLLLLPLPWKW
....bbbbbbbbbbbbbbbbbb......pPPPPPPPPPPPPPWWW
'''
    rows=[r for r in S.strip('\n').split('\n')]
    cmap={'H':P['hood'],'h':P['habit'],'s':P['habitd'],'O':P['clawd'],'R':P['rope'],
          'W':P['wood'],'K':P['woodd'],'P':P['paper'],'p':P['paperd'],'L':P['ink'],'B':P['bench'],'b':P['benchd']}
    cu=8
    sh=len(rows); sx=18; sy=40-sh-1  # in scene units, bottom on floor
    # shadow
    out.append(f'<rect x="{(sx+1)*U}" y="{(sy+sh)*U}" width="{46*U-0}" height="{U}" fill="{P["shadow"]}" opacity=".5"/>')
    sg=Grid(); eyes=Grid(); outline=Grid()
    filled=set()
    for y,r in enumerate(rows):
        for x,c in enumerate(r):
            if c=='.': continue
            filled.add((x,y))
            if c=='E': eyes.put(x,y,P['eye'])
            else: sg.put(x,y,cmap[c])
    # eyes on top as separate group
    for y,r in enumerate(rows):
        for x,c in enumerate(r):
            pass
    for (x,y) in filled:
        for dx,dy in ((1,0),(-1,0),(0,1),(0,-1)):
            n=(x+dx,y+dy)
            if n not in filled: outline.put(*n,P['outline'])
    out.append(outline.svg(sx*U,sy*U,cu))
    out.append(sg.svg(sx*U,sy*U,cu))
    # eyes: find E cells from the sprite: positions in hood rows
    ecells=[(x,y) for y,r in enumerate(rows) for x,c in enumerate(r) if c=='E']
    out.append(f'<g class="eyes" fill="{P["eye"]}">{runs(ecells,cu,sx*U,sy*U)}</g>')
    # candle on floor to the left
    cx,cy=sx-5,40-1
    cg=Grid()
    cg.rect(0,-5,2,0,P['candle']); cg.rect(-1,-1,3,0,P['wood'])
    out.append(cg.svg(cx*U,cy*U,U))
    out.append(f'<g class="flame"><rect x="{cx*U+2}" y="{(cy-7)*U}" width="12" height="{2*U}" fill="{P["flame"]}"/><rect x="{cx*U+5}" y="{(cy-6)*U}" width="6" height="{U}" fill="{P["flamec"]}"/></g>')
    if theme=='dark':
        for r in (9,6,3):
            out.append(f'<rect x="{cx*U+8-r*U}" y="{(cy-6)*U-r*U}" width="{2*r*U}" height="{2*r*U}" rx="0" fill="{P["flame"]}" opacity=".06"/>')
    # ---------- text
    tx0=612
    cells,wd=text_cells('claustro'); s=14
    out.append(f'<g fill="{P["accent"]}">{runs(cells,s,tx0+s*0.5,78+s*0.5)}</g>')
    out.append(f'<g fill="{P["word"]}">{runs(cells,s,tx0,78)}</g>')
    tcells,twd=text_cells('Dead simple TUI to save Claude sessions'); ts=3
    out.append(f'<g fill="{P["tag"]}">{runs(tcells,ts,tx0,212)}</g>')
    out.append('</g></svg>')
    return '\n'.join(out), wd*s, twd*ts

PAL = {
 'light': dict(bg='#FBF6EE', wall='#EFE4D2', shade='#D9C9AE', roof='#C9683F', roofd='#A9532F',
   sky='#D7E8EE', sky2='#E6F0F0', hedge='#8DB07A', hedged='#79A067', tree='#5C8A55', col='#E4D6BD', cold='#CDBB9C', cap='#D3C2A4',
   floor='#DDCDB1', floor2='#D3C1A2', star='#fff',
   hood='#6B4430', habit='#7E5239', habitd='#5E3B29', clawd='#D97757', rope='#E8CB8E', wood='#8A5A36', woodd='#5C3A22',
   paper='#FBF1DC', paperd='#E3D2AE', ink='#9C8A72', bench='#BBA685', benchd='#A8916E', eye='#1F1713', outline='#3A2519',
   shadow='#B8A483', candle='#F4E6C8', flame='#F2B33D', flamec='#FFF1B8',
   word='#2E211A', accent='#D97757', tag='#6E5D51'),
 'dark': dict(bg='#14110F', wall='#2B2420', shade='#1E1916', roof='#7A3B24', roofd='#5E2C1B',
   sky='#1A2645', sky2='#213052', hedge='#24402C', hedged='#1D3424', tree='#183022', col='#3A302A', cold='#2F2621', cap='#443830',
   floor='#2A221E', floor2='#241D19', star='#E8E3D0',
   hood='#6B4430', habit='#7E5239', habitd='#5E3B29', clawd='#D97757', rope='#E8CB8E', wood='#8A5A36', woodd='#5C3A22',
   paper='#F4E8CF', paperd='#D6C39C', ink='#9C8A72', bench='#4A3E36', benchd='#3E332C', eye='#1F1713', outline='#0C0907',
   shadow='#0A0807', candle='#F4E6C8', flame='#F2B33D', flamec='#FFF1B8',
   word='#F3E9DC', accent='#D97757', tag='#B3A496'),
}
for t in PAL:
    svg,a,b=build(t)
    open(os.path.join(OUT,f'banner-{t}.svg'),'w').write(svg)
    print(t,a,b)
