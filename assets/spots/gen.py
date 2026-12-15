#!/usr/bin/env python3
"""Compose the claustro README spot illustrations from shared pixel-art parts.

Writes <scene>-light.svg and <scene>-dark.svg for each scene next to this file.
One grid unit is U px; the canvas is 50x40 units (200x160 px).
"""
from pathlib import Path

U = 4
W, H = 50, 40
OUT = Path(__file__).parent

PALETTES = {
    "light": {
        "bg": None, "ink": "#2b1d16", "clawd": "#D97757", "eye": "#1f1410",
        "hood": "#6e4a33", "habit": "#80573c", "rope": "#d8b47a",
        "stone": "#b9b2a8", "stone2": "#9a9389", "paper": "#f4e6c4", "paper2": "#d9c39a",
        "line": "#8a7a60", "pane": "#e9e6e1", "pane2": "#c9c4bc", "dim": "#a8a29a",
        "flame": "#f2a33a", "flame2": "#ffd86b", "wax": "#efe4cf", "wood": "#8b5e3c",
        "wood2": "#6b4429", "ground": "#d9d3ca", "bundle": "#5f7f9e", "accent": "#D97757",
    },
    "dark": {
        "bg": None, "ink": "#0b0806", "clawd": "#E08260", "eye": "#140d0a",
        "hood": "#94684a", "habit": "#a7795a", "rope": "#e8c98f",
        "stone": "#5c636e", "stone2": "#474d57", "paper": "#efe0bc", "paper2": "#cdb68a",
        "line": "#7d6c52", "pane": "#2a313b", "pane2": "#3b434f", "dim": "#6b7380",
        "flame": "#f5a940", "flame2": "#ffe07a", "wax": "#e6dac4", "wood": "#9c6b45",
        "wood2": "#7a5133", "ground": "#2d333c", "bundle": "#7397bb", "accent": "#E08260",
    },
}

# Monk Clawd, 16x15. Keys map to palette names; '.' is empty.
# The ink outline is added automatically around every filled cell.
MONK = [
    "....hhhhhhhh....",
    "...hhhhhhhhhh...",
    "..hhCCCCCCCChh..",
    "..hCCCCCCCCCCh..",
    "..hCCECCCCECCh..",
    "..hCCECCCCECCh..",
    "..hCCCCCCCCCCh..",
    "CCbbbbbbbbbbbbCC",
    "CCbbbbbbbbbbbbCC",
    "..bbbbbbbbbbbb..",
    "..RRRRRRRRRRRR..",
    "..bbbbbbbbRbbb..",
    "..bbbbbbbbRbbb..",
    "...C.C....C.C...",
    "...C.C....C.C...",
]
# Variant: arms raised beside the hood (overwhelmed). Starts 4 rows higher.
MONK_UP = [
    "C..............C",
    "C..............C",
    "b..............b",
    "b...hhhhhhhh...b",
    "b..hhhhhhhhhh..b",
    "b.hhCCCCCCCChh.b",
    "b.hCCCCCCCCCCh.b",
    "b.hCCECCCCECCh.b",
    "b.hCCECCCCECCh.b",
    "b.hCCCCCCCCCCh.b",
    "bbbbbbbbbbbbbbbb",
    "..bbbbbbbbbbbb..",
    "..bbbbbbbbbbbb..",
    "..RRRRRRRRRRRR..",
    "..bbbbbbbbRbbb..",
    "..bbbbbbbbRbbb..",
    "...C.C....C.C...",
    "...C.C....C.C...",
]
ZED = ["ddd", "..d", ".d.", "d..", "ddd"]
ZED_S = ["dd", ".d", "d.", "dd"]
KEYS = {"h": "hood", "b": "habit", "C": "clawd", "E": "eye", "R": "rope",
        "P": "paper", "p": "paper2", "l": "line", "w": "wood", "W": "wood2",
        "F": "flame", "f": "flame2", "x": "wax", "s": "stone", "S": "stone2",
        "B": "bundle", "k": "ink", "a": "accent", "d": "dim", "q": "pane", "Q": "pane2"}


class Canvas:
    def __init__(self, pal):
        self.pal = pal
        self.cells = {}      # (x, y) -> color name
        self.outlined = set()

    def rect(self, x, y, w, h, color):
        for i in range(x, x + w):
            for j in range(y, y + h):
                self.cells[(i, j)] = color

    def sprite(self, grid, x, y, outline=True, flip=False):
        pts = []
        for j, row in enumerate(grid):
            if flip:
                row = row[::-1]
            for i, ch in enumerate(row):
                if ch != ".":
                    self.cells[(x + i, y + j)] = KEYS[ch]
                    pts.append((x + i, y + j))
        if outline:
            self.outlined |= set(pts)

    def svg(self, title):
        cells = dict(self.cells)
        # Outline: ink on empty 4-neighbours of outlined cells.
        for (x, y) in self.outlined:
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                n = (x + dx, y + dy)
                if n not in cells:
                    cells[n] = "ink"
        out = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W*U}" height="{H*U}" '
               f'viewBox="0 0 {W} {H}" shape-rendering="crispEdges" role="img" aria-label="{title}">',
               f"<title>{title}</title>"]
        # Merge horizontal runs of one color into single rects.
        for y in range(-2, H + 2):
            x = -2
            while x < W + 2:
                c = cells.get((x, y))
                if c is None:
                    x += 1
                    continue
                x0 = x
                while cells.get((x, y)) == c:
                    x += 1
                if 0 <= y < H and min(x, W) > max(x0, 0):
                    out.append(f'<rect x="{max(x0,0)}" y="{y}" width="{min(x,W)-max(x0,0)}" height="1" fill="{self.pal[c]}"/>')
        out.append("</svg>")
        return "\n".join(out) + "\n"


def ground(c, y=37):
    c.rect(2, y, W - 4, 1, "ground")


def candle(c, x, y, h=4):
    c.rect(x + 1, y - 3, 1, 1, "flame2")
    c.rect(x, y - 2, 3, 1, "flame")
    c.rect(x + 1, y - 2, 1, 1, "flame2")
    c.rect(x + 1, y - 1, 1, 1, "ink")
    c.rect(x, y, 3, h, "wax")


def pane(c, x, y, w=8, h=6, busy=False):
    c.rect(x, y, w, h, "pane2")
    c.rect(x + 1, y + 1, w - 2, h - 2, "pane")
    c.rect(x + 2, y + 2, 2, 1, "accent" if busy else "dim")
    c.rect(x + 2, y + 3, w - 5, 1, "dim")


def scene_why(c):
    ground(c)
    # Wall of idle panes, one still busy.
    for row in range(3):
        for col in range(5):
            if row == 2 and 1 <= col <= 3:
                continue
            pane(c, 1 + col * 10, 1 + row * 7, busy=(row, col) == (0, 3))
    # Idle panes snore.
    c.sprite(ZED_S, 42, 23, outline=False)
    c.sprite(ZED, 45, 25, outline=False)
    c.sprite(MONK_UP, 17, 19)
    # Alarm marks.
    for x in (36, 38):
        c.rect(x, 19, 1, 3, "accent")
        c.rect(x, 23, 1, 1, "accent")
    for x, h in ((3, 4), (7, 3), (39, 4), (43, 3)):
        candle(c, x, 37 - h, h)


def scene_install(c):
    ground(c)
    # Cloister gate: two pillars and a stepped arch.
    gx, gy, gw = 28, 6, 20
    c.rect(gx, gy + 4, 4, 31 - gy, "stone")
    c.rect(gx + gw - 4, gy + 4, 4, 31 - gy, "stone")
    for i, (dx, w) in enumerate(((6, 8), (3, 14), (1, 18), (0, 20))):
        c.rect(gx + dx, gy + i, w, 1, "stone")
    c.rect(gx + 4, gy + 4, gw - 8, 1, "stone")
    c.rect(gx + 7, gy + 5, gw - 14, 1, "stone")
    for yy in range(gy + 8, 37, 4):
        c.rect(gx, yy, 4, 1, "stone2")
        c.rect(gx + gw - 4, yy, 4, 1, "stone2")
    c.rect(gx + 4, gy + 6, gw - 8, 31 - gy, "pane2")
    c.rect(gx + 9, gy + 1, 2, 2, "flame")
    # Monk walking to the gate, bundle on a stick over the shoulder.
    c.sprite(MONK, 11, 22)
    for i in range(8):
        c.rect(11 - i, 29 - i, 1, 1, "wood")
    c.sprite([".BBBBB.", "BBBaBBB", "BBBBBBB", "BBBBBBB", ".BBBBB."], 1, 16)
    c.rect(11, 29, 2, 2, "clawd")


def scene_quickstart(c):
    ground(c)
    candle(c, 5, 33, 4)
    candle(c, 42, 33, 4)
    c.sprite(MONK, 17, 22)
    # Open scroll held below the face; the hands grip the rods.
    c.sprite([
        "WppppppppppppppppppW",
        "WPaPllllllPPPPPPPPPW",
        "WPPPPPPPPPPPPPPPPPPW",
        "WPaPllllllllllPPPPPW",
        "WPPPPPPPPPPPPPPPPPPW",
        "WppppppppppppppppppW",
    ], 15, 29)
    c.rect(15, 30, 1, 2, "clawd")
    c.rect(34, 30, 1, 2, "clawd")


def scene_how(c):
    ground(c)
    candle(c, 2, 33, 4)
    c.sprite(MONK, 7, 22)
    # Lectern with an open ledger.
    c.rect(24, 30, 18, 2, "wood")
    c.rect(31, 32, 4, 5, "wood2")
    c.rect(28, 36, 10, 1, "wood2")
    c.sprite([
        "PPPPPPPPkPPPPPPPP",
        "PllllllPkPllllllP",
        "PPPPPPPPkPPPPPPPP",
        "PlllllPPkPllllPPP",
        "PPPPPPPPkPPPPPPPP",
    ], 24, 25)
    # Quill left in its inkpot, away from the book: read-only.
    c.sprite([
        "...P",
        "..PP",
        "..P.",
        ".P..",
        ".P..",
        "kkk.",
        "kkk.",
    ], 44, 30)


SCENES = {
    "why": ("claustro: a monk overwhelmed by a wall of idle panes", scene_why),
    "install": ("claustro: a monk arriving at the cloister gate", scene_install),
    "quickstart": ("claustro: a monk reading a scroll", scene_quickstart),
    "how-it-works": ("claustro: a monk reading a ledger, quill set aside", scene_how),
}

if __name__ == "__main__":
    for name, (title, fn) in SCENES.items():
        for theme, pal in PALETTES.items():
            c = Canvas(pal)
            fn(c)
            (OUT / f"{name}-{theme}.svg").write_text(c.svg(title))
