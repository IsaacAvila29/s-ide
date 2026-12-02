#!/usr/bin/env python3
"""Genera los iconos SVG del explorador (estilo Material Icon Theme) en assets/icons/.

Uso: python3 scripts/gen-icons.py

Cada icono se dibuja en una rejilla de 24x24. Las letras se trazan con líneas (sin
fuentes), y los recortes se hacen con máscaras, para que todo lo dibuje usvg tal cual.
Las carpetas son la silueta de la carpeta en un color más un glifo claro abajo a la
derecha, como en Material Icon Theme; cada una tiene su variante abierta.
"""

import pathlib
import sys

OUT = pathlib.Path(__file__).resolve().parent.parent / "assets" / "icons"

# GPUI rasteriza el SVG a su tamaño intrínseco: 32px queda nítido a 16px en Retina.
SIZE = 32


def svg(body: str) -> str:
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE}" height="{SIZE}" '
        f'viewBox="0 0 24 24">{body}</svg>\n'
    )


def tint(color: str, amount: float) -> str:
    """Mezcla `color` con blanco; `amount` 0 deja el color, 1 lo vuelve blanco."""
    r, g, b = (int(color[i : i + 2], 16) for i in (1, 3, 5))
    mix = lambda c: round(c + (255 - c) * amount)
    return f"#{mix(r):02x}{mix(g):02x}{mix(b):02x}"


# ---------------------------------------------------------------------------
# Letras de trazo: cada una cabe en una caja de 4x6 con el origen arriba a la izquierda.

LETTERS = {
    "A": "M0 6L2 0 4 6M.7 4H3.3",
    "C": "M4 1C3.5.4 2.8 0 2 0 .9 0 0 1.3 0 3s.9 3 2 3c.8 0 1.5-.4 2-1",
    "D": "M0 0V6H1.6C3 6 4 4.8 4 3S3 0 1.6 0z",
    "F": "M4 0H0V6M0 2.8H3",
    "G": "M4 1C3.5.4 2.8 0 2 0 .9 0 0 1.3 0 3s.9 3 2 3c1.2 0 2-.8 2-2V3.4H2.4",
    "H": "M0 0V6M4 0V6M0 3H4",
    "J": "M3.5 0V4.2C3.5 5.3 2.8 6 1.8 6 1 6 .3 5.6 0 5",
    "M": "M0 6V0L2 3.5 4 0V6",
    "N": "M0 6V0L4 6V0",
    "O": "M2 0C.9 0 0 1.3 0 3s.9 3 2 3 2-1.3 2-3S3.1 0 2 0z",
    "P": "M0 6V0H2.3C3.3 0 4 .7 4 1.7S3.3 3.4 2.3 3.4H0",
    "R": "M0 6V0H2.3C3.3 0 4 .7 4 1.7S3.3 3.4 2.3 3.4H0M2.2 3.4L4 6",
    "S": "M4 .8C3.4.2 2.8 0 2 0 .9 0 0 .6 0 1.6 0 3.6 4 2.4 4 4.4 4 5.4 3.1 6 2 6 1.2 6 .5 5.7 0 5.2",
    "T": "M0 0H4M2 0V6",
    "Y": "M0 0L2 3 4 0M2 3V6",
    "+": "M2 1.3V4.7M.3 3H3.7",
    "#": "M1.4.4L.9 5.6M3.1.4L2.6 5.6M0 2H4M0 4H4",
}


def text(s: str, cx: float, top: float, height: float, stroke: float, color: str,
         gap: float = 1.6) -> str:
    """Traza `s` centrado en `cx`, con la parte de arriba en `top`."""
    k = height / 6
    advance = (4 + gap) * k
    width = len(s) * 4 * k + (len(s) - 1) * gap * k
    x = cx - width / 2
    paths = []
    for i, ch in enumerate(s):
        paths.append(
            f'<path d="{LETTERS[ch]}" transform="translate({x + i * advance:.2f} {top:.2f}) '
            f'scale({k:.3f})" stroke-width="{stroke / k:.3f}"/>'
        )
    return (
        f'<g fill="none" stroke="{color}" stroke-linecap="round" stroke-linejoin="round">'
        + "".join(paths)
        + "</g>"
    )


def cut(shape: str, holes: str, color: str) -> str:
    """Pinta `shape` en `color` con `holes` (dibujados en negro) recortados."""
    return (
        '<mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">'
        '<rect width="24" height="24" fill="#fff"/>'
        f"{holes}</mask>"
        f'<g mask="url(#m)" fill="{color}">{shape}</g>'
    )


def stroke(d: str, color: str, width: float = 2) -> str:
    return (
        f'<path d="{d}" fill="none" stroke="{color}" stroke-width="{width}" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
    )


# Formas base.
DOC = '<path d="M6 2h8l6 6v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z"/>'
BADGE = '<rect x="2" y="2" width="20" height="20" rx="3"/>'
HEXAGON = '<path d="M12 1.5l9.1 5.25v10.5L12 22.5l-9.1-5.25V6.75z"/>'
SHIELD = '<path d="M3 2h18l-1.6 18L12 22.5 4.6 20z"/>'


def gear(teeth: int, body: float = 7.2, tooth: float = 3.6) -> str:
    rects = "".join(
        f'<rect x="{12 - tooth / 2}" y="1.2" width="{tooth}" height="5" rx=".8" '
        f'transform="rotate({i * 360 / teeth:.1f} 12 12)"/>'
        for i in range(teeth)
    )
    return rects + f'<circle cx="12" cy="12" r="{body}"/>'


def document(color: str, holes: str = "") -> str:
    fold = f'<path d="M14 2l6 6h-4a2 2 0 0 1-2-2z" fill="{tint(color, .45)}"/>'
    return cut(DOC, holes, color) + fold


# ---------------------------------------------------------------------------
# Iconos de archivo.

BLACK = "#000"
FILES = {}


def file_icon(name):
    def register(fn):
        FILES[name] = fn()
        return fn
    return register


@file_icon("file")
def _():
    return document("#90a4ae")


@file_icon("text")
def _():
    return document("#90a4ae", stroke("M8 12h8M8 15.5h8M8 19h5", BLACK, 1.6))


@file_icon("log")
def _():
    return document("#afb42b", stroke("M8 12h8M8 15.5h6M8 19h8", BLACK, 1.6))


@file_icon("pdf")
def _():
    return document("#ef5350", text("PDF", 12, 13, 5, 1.3, BLACK, gap=1.2))


@file_icon("zip")
def _():
    zipper = "".join(
        f'<rect x="{9 if i % 2 else 11}" y="{3 + i * 2}" width="2" height="2" fill="#000"/>'
        for i in range(6)
    )
    return document("#afb42b", zipper + '<rect x="9" y="15" width="4" height="4" rx="1" fill="#000"/>')


@file_icon("rust")
def _():
    return cut(gear(10), text("R", 12, 8, 8, 2.1, BLACK), "#ff7043")


@file_icon("typescript")
def _():
    return cut(BADGE, text("TS", 13.2, 10, 8.5, 2.1, BLACK), "#0288d1")


@file_icon("javascript")
def _():
    return cut(BADGE, text("JS", 13.2, 10, 8.5, 2.1, BLACK), "#fbc02d")


def react(color):
    orbit = '<ellipse cx="12" cy="12" rx="10" ry="3.9" fill="none" stroke="{c}" stroke-width="1.5"{t}/>'
    rings = "".join(
        orbit.format(c=color, t=f' transform="rotate({a} 12 12)"' if a else "") for a in (0, 60, 120)
    )
    return rings + f'<circle cx="12" cy="12" r="2.1" fill="{color}"/>'


@file_icon("react-ts")
def _():
    return react("#0288d1")


@file_icon("react")
def _():
    return react("#00bcd4")


@file_icon("json")
def _():
    braces = (
        "M8 3C6 3 5.5 4 5.5 5.5v3c0 1.5-.8 3.5-3 3.5 2.2 0 3 2 3 3.5v3C5.5 20 6 21 8 21"
        "M16 3c2 0 2.5 1 2.5 2.5v3c0 1.5.8 3.5 3 3.5-2.2 0-3 2-3 3.5v3c0 1.5-.5 2.5-2.5 2.5"
    )
    dots = "".join(f'<circle cx="{x}" cy="12" r="1.2" fill="#fbc02d"/>' for x in (9.5, 12, 14.5))
    return stroke(braces, "#fbc02d", 2) + dots


@file_icon("toml")
def _():
    return stroke("M7 3H4v18h3M17 3h3v18h-3", "#8d6e63", 2) + stroke("M8 8h8M12 8v9", "#8d6e63", 2.4)


@file_icon("yaml")
def _():
    lines = "M3 5h8M7 10h10M7 15h13M3 20h9"
    return stroke(lines, "#f44336", 2.4)


@file_icon("markdown")
def _():
    holes = stroke("M5 15.5V8.5l2.75 3.5 2.75-3.5v7", BLACK, 1.8) + stroke(
        "M16.5 8.5v7M14 13l2.5 2.5L19 13", BLACK, 1.8
    )
    return cut('<rect x="1" y="5" width="22" height="14" rx="2.5"/>', holes, "#42a5f5")


@file_icon("html")
def _():
    return cut(SHIELD, stroke("M10 8l-4 4 4 4M14 8l4 4-4 4", BLACK, 2), "#e44d26")


@file_icon("css")
def _():
    return cut(SHIELD, text("#", 12, 7, 9, 1.9, BLACK), "#42a5f5")


@file_icon("sass")
def _():
    return cut('<circle cx="12" cy="12" r="10.5"/>', text("S", 12, 6.5, 11, 2.3, BLACK), "#ec407a")


@file_icon("python")
def _():
    snake = (
        "M11.8 2C7 2 7.3 4.1 7.3 4.1v2.3h4.6V7H5.5S2.4 6.7 2.4 11.6s2.7 4.7 2.7 4.7h1.6v-2.3"
        "s-.1-2.7 2.7-2.7h4.6s2.6 0 2.6-2.5V4.6S17 2 11.8 2z"
    )
    blue = f'<path d="{snake}" fill="#42a5f5"/><circle cx="9.4" cy="4.4" r=".9" fill="#fff"/>'
    yellow = (
        f'<g transform="rotate(180 12 12)"><path d="{snake}" fill="#fdd835"/>'
        '<circle cx="9.4" cy="4.4" r=".9" fill="#fff"/></g>'
    )
    return blue + yellow


@file_icon("go")
def _():
    speed = stroke("M1.5 9.5H4M1 12h2.5M1.5 14.5H4", "#00acc1", 1.4)
    return speed + text("GO", 14, 8, 8, 2.3, "#00acc1", gap=1.4)


@file_icon("c")
def _():
    return cut(HEXAGON, text("C", 12, 7.5, 9, 2.3, BLACK), "#0277bd")


@file_icon("cpp")
def _():
    return cut(HEXAGON, text("C++", 12, 9, 6, 1.6, BLACK, gap=.9), "#0288d1")


@file_icon("h")
def _():
    return cut(HEXAGON, text("H", 12, 7.5, 9, 2.3, BLACK), "#7e57c2")


@file_icon("csharp")
def _():
    return cut(HEXAGON, text("C#", 12, 9, 6, 1.6, BLACK, gap=1.2), "#8e24aa")


@file_icon("java")
def _():
    color = "#f44336"
    cup = f'<path d="M4.5 11h11.5v4.5a5.5 5.5 0 0 1-5.5 5.5H10a5.5 5.5 0 0 1-5.5-5.5z" fill="{color}"/>'
    handle = stroke("M16 12.5h1.6a2.6 2.6 0 0 1 0 5.2H15.5", color, 1.7)
    steam = stroke("M8.5 2.5c-1.2 1.4 1.2 2.2 0 3.8M12 3.5c-1.2 1.4 1.2 2.2 0 3.8", color, 1.5)
    return cup + handle + steam + stroke("M3 22.5h15", color, 1.3)


@file_icon("kotlin")
def _():
    return (
        '<path d="M3 3h18L12 12l9 9H3z" fill="#7e57c2"/>'
        '<path d="M3 3h9L3 12z" fill="#ff7043"/>'
    )


@file_icon("swift")
def _():
    bird = (
        "M17.6 16.2c1.9-3.5.3-7.7-3.4-10.5 1.6 2.4 2.1 5.2 1.2 7.2C12.9 11 9.6 8.6 6.4 6.6"
        "c2.4 2.3 4.6 4.6 6.2 6.4-2.6-1.2-5.6-3-8.1-5 2.4 3.7 6.2 7.5 10.4 8.6-2.1.8-5 .7-7.6-.3"
        "2.1 1.9 5.2 3 8.2 2.6 1.2-.2 2.1-.7 2.9-.7.9 0 1.6.6 1.9 1.5.6-1.3.2-2.8-.7-3.5z"
    )
    return cut(BADGE, f'<path d="{bird}" fill="#000"/>', "#ff6d00")


@file_icon("php")
def _():
    return cut('<ellipse cx="12" cy="12" rx="11" ry="7.5"/>', text("PHP", 12, 9, 6, 1.5, BLACK, gap=1.1),
               "#7986cb")


@file_icon("ruby")
def _():
    facets = stroke("M2 9h20M7 3l5 6 5-6M12 9v12.5M2 9l10 12.5L22 9", BLACK, .9)
    return cut('<path d="M7 3h10l5 6-10 13L2 9z"/>', facets, "#e53935")


@file_icon("console")
def _():
    return cut('<rect x="1.5" y="3.5" width="21" height="17" rx="2.5"/>',
               stroke("M5.5 9l4 3-4 3M12 15.5h6", BLACK, 2), "#ff7043")


def database(color):
    body = '<path d="M4 5.5c0-1.9 3.6-3.5 8-3.5s8 1.6 8 3.5v13c0 1.9-3.6 3.5-8 3.5s-8-1.6-8-3.5z"/>'
    rims = stroke("M4 5.5c0 1.9 3.6 3.5 8 3.5s8-1.6 8-3.5M4 12c0 1.9 3.6 3.5 8 3.5s8-1.6 8-3.5", BLACK, 1.2)
    return cut(body, rims, color)


@file_icon("database")
def _():
    return database("#ffca28")


@file_icon("table")
def _():
    grid = stroke("M2.5 9h19M2.5 14.5h19M9 4v16", BLACK, 1.3)
    return cut('<rect x="2" y="3.5" width="20" height="17" rx="2"/>', grid, "#4caf50")


@file_icon("svelte")
def _():
    return text("S", 12, 2.5, 19, 4, "#ff3e00")


@file_icon("astro")
def _():
    return (
        '<path d="M12 1.5l7.5 16.5h-4.2L12 10.4 8.7 18H4.5z" fill="#7c4dff"/>'
        '<path d="M8.6 19.5c1 2.3 2.2 3 3.4 3s2.4-.7 3.4-3c-1.1.6-2.2.8-3.4.8s-2.3-.2-3.4-.8z" fill="#ff7043"/>'
    )


@file_icon("graphql")
def _():
    color = "#e535ab"
    hexagon = stroke("M12 2.5l8.2 4.75v9.5L12 21.5l-8.2-4.75v-9.5z", color, 1.2)
    triangle = stroke("M12 2.5l8.2 14.25H3.8z", color, 1.2)
    dots = "".join(
        f'<circle cx="{x}" cy="{y}" r="1.9" fill="{color}"/>'
        for x, y in ((12, 2.5), (20.2, 7.25), (20.2, 16.75), (12, 21.5), (3.8, 16.75), (3.8, 7.25))
    )
    return hexagon + triangle + dots


@file_icon("vue")
def _():
    return (
        '<path d="M1.5 3h4.3L12 13.6 18.2 3h4.3L12 21z" fill="#41b883"/>'
        '<path d="M5.8 3h3.6L12 7.5 14.6 3h3.6L12 13.6z" fill="#35495e"/>'
    )


@file_icon("lock")
def _():
    color = "#ffd54f"
    shackle = stroke("M7.5 10.5V7.5a4.5 4.5 0 0 1 9 0v3", color, 2.4)
    keyhole = '<circle cx="12" cy="15" r="1.8" fill="#000"/><rect x="11.2" y="15" width="1.6" height="4" fill="#000"/>'
    return shackle + cut('<rect x="4" y="10" width="16" height="12" rx="2"/>', keyhole, color)


@file_icon("git")
def _():
    branch = (
        stroke("M12 7.5v9M12 10.5l3.5 0", BLACK, 1.6)
        + "".join(f'<circle cx="{x}" cy="{y}" r="1.9" fill="#000"/>' for x, y in ((12, 7.5), (12, 16.5), (15.5, 10.5)))
    )
    return cut('<rect x="4.5" y="4.5" width="15" height="15" rx="2.5" transform="rotate(45 12 12)"/>',
               branch, "#f4511e")


@file_icon("docker")
def _():
    color = "#0288d1"
    whale = (
        "M1.5 12.5h17.8c.9-1.5 2.3-2 3.2-1.7-.3 1.5-1.3 2.3-2.4 2.5-1.3 4.2-5.3 7.2-10.6 7.2"
        "-4.7 0-7.6-3-8-8z"
    )
    boxes = "".join(
        f'<rect x="{x}" y="{y}" width="2.8" height="2.8" rx=".3" fill="{color}"/>'
        for x, y in ((3.5, 8.8), (6.8, 8.8), (10.1, 8.8), (13.4, 8.8), (6.8, 5.5), (10.1, 5.5), (10.1, 2.2))
    )
    return f'<path d="{whale}" fill="{color}"/>' + boxes


def picture(color):
    holes = '<path d="M4.5 17.5l4.5-5.5 3.2 3.8 2.6-3.1 4.7 4.8z" fill="#000"/><circle cx="8" cy="8.5" r="1.9" fill="#000"/>'
    return cut('<rect x="2" y="4" width="20" height="16" rx="2"/>', holes, color)


@file_icon("image")
def _():
    return picture("#26a69a")


@file_icon("svg")
def _():
    color = "#ffb300"
    curve = stroke("M4 18.5C6 5 18 19 20 5.5", color, 2)
    handles = stroke("M4 18.5L10 6M20 5.5L14 18", color, .9)
    nodes = "".join(f'<rect x="{x - 1.7}" y="{y - 1.7}" width="3.4" height="3.4" fill="{color}"/>'
                    for x, y in ((4, 18.5), (20, 5.5)))
    knobs = "".join(f'<circle cx="{x}" cy="{y}" r="1.5" fill="{color}"/>' for x, y in ((10, 6), (14, 18)))
    return curve + handles + nodes + knobs


@file_icon("font")
def _():
    return text("A", 12, 3, 18, 3, "#f44336")


@file_icon("audio")
def _():
    color = "#ef5350"
    return (
        stroke("M9 18V5.5l11-2.5v13", color, 2)
        + f'<circle cx="6" cy="18" r="3" fill="{color}"/><circle cx="17" cy="16" r="3" fill="{color}"/>'
    )


@file_icon("video")
def _():
    return cut('<rect x="2" y="4" width="20" height="16" rx="2"/>',
               '<path d="M10 8.5v7l6-3.5z" fill="#000"/>', "#ff9800")


@file_icon("readme")
def _():
    holes = '<circle cx="12" cy="7.3" r="1.6" fill="#000"/>' + stroke("M12 11v6.5", BLACK, 2.6)
    return cut('<circle cx="12" cy="12" r="10.5"/>', holes, "#42a5f5")


@file_icon("license")
def _():
    color = "#ffca28"
    ribbon = f'<path d="M8.3 13.5L6.8 22l5.2-2.6 5.2 2.6-1.5-8.5z" fill="{tint(color, .0)}"/>'
    seal = cut('<circle cx="12" cy="9" r="7"/>', '<circle cx="12" cy="9" r="3.8" fill="none" stroke="#000" stroke-width="1.2"/>', color)
    return ribbon + seal


@file_icon("tune")
def _():
    color = "#fbc02d"
    lines = stroke("M3 6h18M3 12h18M3 18h18", tint(color, .0), 1.6)
    knobs = "".join(f'<circle cx="{x}" cy="{y}" r="2.7" fill="{color}"/>' for x, y in ((8, 6), (16, 12), (7, 18)))
    return lines + knobs


@file_icon("settings")
def _():
    return cut(gear(8), '<circle cx="12" cy="12" r="3" fill="#000"/>', "#42a5f5")


@file_icon("npm")
def _():
    return cut(BADGE, '<path d="M6 18V6h12v12h-3.6V9.6H12V18z" fill="#000"/>', "#e53935")


def cube(color):
    return (
        f'<path d="M12 2l9 4.6-9 4.6-9-4.6z" fill="{tint(color, .35)}"/>'
        f'<path d="M2.8 7.9l8.4 4.3V22l-8.4-4.3z" fill="{color}"/>'
        f'<path d="M12.8 12.2l8.4-4.3v9.8L12.8 22z" fill="{color}"/>'
    )


@file_icon("cargo")
def _():
    return cube("#ff7043")


@file_icon("xml")
def _():
    return stroke("M8 6l-6 6 6 6M16 6l6 6-6 6M14 3.5l-4 17", "#8bc34a", 2.2)


@file_icon("code")
def _():
    return stroke("M8 6l-6 6 6 6M16 6l6 6-6 6M14 3.5l-4 17", "#78909c", 2.2)


@file_icon("makefile")
def _():
    return cut(BADGE, text("M", 12, 7, 10, 2.4, BLACK), "#ef5350")


@file_icon("key")
def _():
    color = "#ffb300"
    return cut('<circle cx="8" cy="12" r="5.5"/><path d="M12 10.6h10v2.8h-2v3h-2.8v-3H12z"/>',
               '<circle cx="7" cy="12" r="1.8" fill="#000"/>', color)


# ---------------------------------------------------------------------------
# Glifos de las carpetas: (color del glifo, color de la carpeta) -> SVG en 24x24.

def g_code(g, f):
    return stroke("M8 5l-6.5 7L8 19M16 5l6.5 7L16 19M14.2 2.5L9.8 21.5", g, 3)


def g_doc(g, f):
    return cut(DOC, stroke("M8 12h8M8 16h8", BLACK, 2.2), g)


def g_check(g, f):
    return stroke("M3.5 12.5l5.5 5.5L20.5 6", g, 4)


def g_terminal(g, f):
    return stroke("M3 6l7 6-7 6M12 19h9", g, 3.4)


def g_image(g, f):
    return picture(g)


def g_gear(g, f):
    return cut(gear(8), '<circle cx="12" cy="12" r="3.2" fill="#000"/>', g)


def g_git(g, f):
    return (
        stroke("M7 7.4v9.2M17 9.4c0 4.2-10 3-10 7.2", g, 2.6)
        + "".join(f'<circle cx="{x}" cy="{y}" r="2.9" fill="{g}"/>' for x, y in ((7, 5), (7, 19), (17, 7)))
    )


def g_hexagon(g, f):
    return cut(HEXAGON, stroke("M12 6.5l4.8 2.75v5.5L12 17.5l-4.8-2.75v-5.5z", BLACK, 2), g)


def g_box(g, f):
    return cube(g)


def g_grid(g, f):
    return "".join(
        f'<rect x="{x}" y="{y}" width="9" height="9" rx="2" fill="{g}"/>'
        for x, y in ((2, 2), (13, 2), (2, 13), (13, 13))
    )


def g_books(g, f):
    return (
        f'<rect x="2" y="3" width="5" height="18" rx="1" fill="{g}"/>'
        f'<rect x="8.5" y="5" width="5" height="16" rx="1" fill="{g}"/>'
        f'<rect x="16.3" y="4" width="5" height="17" rx="1" fill="{g}" transform="rotate(-15 18.8 12.5)"/>'
    )


def g_globe(g, f):
    return stroke("M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20zM12 2c-5 5-5 15 0 20M12 2c5 5 5 15 0 20M2 12h20", g, 2.2)


def g_hash(g, f):
    return stroke("M9.5 3L7.5 21M16.5 3l-2 18M3.5 8.5h18M2.5 15.5h18", g, 3)


def g_braces(g, f):
    return stroke(
        "M8 3C6 3 5.5 4 5.5 5.5v3c0 1.5-.8 3.5-3 3.5 2.2 0 3 2 3 3.5v3C5.5 20 6 21 8 21"
        "M16 3c2 0 2.5 1 2.5 2.5v3c0 1.5.8 3.5 3 3.5-2.2 0-3 2-3 3.5v3c0 1.5-.5 2.5-2.5 2.5",
        g, 2.8,
    )


def g_wrench(g, f):
    return (
        '<path d="M21.5 7.5a5.5 5.5 0 0 1-7.4 5.2l-7.4 7.4a2.3 2.3 0 0 1-3.3-3.3l7.4-7.4'
        f'A5.5 5.5 0 0 1 16.5 2l-3.3 3.3.9 3.7 3.7.9z" fill="{g}"/>'
    )


def g_database(g, f):
    return database(g)


def g_sparkle(g, f):
    return f'<path d="M12 1.5c.7 5.3 5.2 9.8 10.5 10.5-5.3.7-9.8 5.2-10.5 10.5C11.3 17.2 6.8 12.7 1.5 12 6.8 11.3 11.3 6.8 12 1.5z" fill="{g}"/>'


def g_lock(g, f):
    return stroke("M7.5 10.5V7.5a4.5 4.5 0 0 1 9 0v3", g, 2.8) + cut(
        '<rect x="4" y="10" width="16" height="12" rx="2"/>', '<circle cx="12" cy="16" r="2" fill="#000"/>', g
    )


def g_play(g, f):
    return f'<path d="M6 3.5v17a1 1 0 0 0 1.5.9l14-8.5a1 1 0 0 0 0-1.8l-14-8.5A1 1 0 0 0 6 3.5z" fill="{g}"/>'


def g_plug(g, f):
    return (
        stroke("M8.5 2v5M15.5 2v5M12 18v4", g, 2.6)
        + f'<path d="M5 7h14v4a7 7 0 0 1-14 0z" fill="{g}"/>'
    )


def g_palette(g, f):
    return cut(
        '<path d="M12 2a10 10 0 0 0 0 20c1.4 0 2-1 1.4-2.2-.7-1.4.2-2.8 1.8-2.8H18a4 4 0 0 0 4-4C22 6.5 17.5 2 12 2z"/>',
        "".join(f'<circle cx="{x}" cy="{y}" r="1.7" fill="#000"/>' for x, y in ((7, 11), (9.5, 6.8), (14.5, 6.8))),
        g,
    )


FOLDER_CLOSED = "M10 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-8l-2-2z"
FOLDER_OPEN = (
    "M19 20H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h6l2 2h7a2 2 0 0 1 2 2H4v10l2.14-8h17.07"
    "l-2.28 8.5A2 2 0 0 1 19 20z"
)

# nombre -> (color de la carpeta, glifo)
FOLDERS = {
    "folder": ("#90a4ae", None),
    "folder-src": ("#4caf50", g_code),
    "folder-docs": ("#0288d1", g_doc),
    "folder-test": ("#00bfa5", g_check),
    "folder-scripts": ("#546e7a", g_terminal),
    "folder-images": ("#26a69a", g_image),
    "folder-config": ("#00acc1", g_gear),
    "folder-git": ("#f4511e", g_git),
    "folder-github": ("#607d8b", g_git),
    "folder-node": ("#8bc34a", g_hexagon),
    "folder-dist": ("#e57373", g_box),
    "folder-components": ("#ffb300", g_grid),
    "folder-lib": ("#afb42b", g_books),
    "folder-public": ("#039be5", g_globe),
    "folder-i18n": ("#5c6bc0", g_globe),
    "folder-styles": ("#ec407a", g_hash),
    "folder-api": ("#ffa000", g_braces),
    "folder-utils": ("#7cb342", g_wrench),
    "folder-database": ("#fbc02d", g_database),
    "folder-claude": ("#ff7043", g_sparkle),
    "folder-vscode": ("#2196f3", g_gear),
    "folder-secure": ("#f9a825", g_lock),
    "folder-app": ("#ef5350", g_play),
    "folder-plugin": ("#7e57c2", g_plug),
    "folder-theme": ("#ab47bc", g_palette),
}


def folder(color, glyph, open_):
    body = f'<path d="{FOLDER_OPEN if open_ else FOLDER_CLOSED}" fill="{color}"/>'
    if glyph is None:
        return body
    # El glifo va claro, abajo a la derecha, como en Material Icon Theme.
    return body + f'<g transform="translate(11 10.5) scale(.5)">{glyph(tint(color, .72), color)}</g>'


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.glob("*.svg"):
        old.unlink()
    names = []
    for name, body in FILES.items():
        (OUT / f"{name}.svg").write_text(svg(body))
        names.append(name)
    for name, (color, glyph) in FOLDERS.items():
        for open_ in (False, True):
            full = f"{name}-open" if open_ else name
            (OUT / f"{full}.svg").write_text(svg(folder(color, glyph, open_)))
            names.append(full)
    if "--list" in sys.argv:
        print("\n".join(f'    "{n}",' for n in names))
    else:
        print(f"{len(names)} iconos en {OUT}")


if __name__ == "__main__":
    main()
