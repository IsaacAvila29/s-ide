#!/usr/bin/env python3
"""Genera el icono de la app (S-IDE.icns) a partir de assets/icons/s-ide.svg, con el número
de instalación en números romanos dibujado en una insignia arriba a la derecha.

Uso: python3 scripts/app-icon.py <número> <salida.icns>

Las letras se trazan con líneas (sin fuentes) y el SVG se rasteriza con Quick Look
(qlmanage), así que no hace falta instalar nada en macOS.
"""

import pathlib
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCE = ROOT / "assets" / "icons" / "s-ide.svg"

# Letras de trazo en una caja de 6 de alto; el ancho va aparte.
LETTERS = {
    "I": (2.4, "M0 0H2.4M1.2 0V6M0 6H2.4"),
    "V": (4, "M0 0L2 6 4 0"),
    "X": (4, "M0 0L4 6M4 0L0 6"),
    "L": (3.4, "M0 0V6H3.4"),
    "C": (4, "M4 1C3.5.4 2.8 0 2 0 .9 0 0 1.3 0 3s.9 3 2 3c.8 0 1.5-.4 2-1"),
    "D": (4, "M0 0V6H1.6C3 6 4 4.8 4 3S3 0 1.6 0z"),
    "M": (4.4, "M0 6V0L2.2 3.5 4.4 0V6"),
}


def roman(n: int) -> str:
    out = ""
    for value, sym in ((1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"),
                       (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")):
        while n >= value:
            out += sym
            n -= value
    return out


def badge(numeral: str) -> str:
    """Insignia roja con el numeral, anclada a la esquina superior derecha del mosaico."""
    height, k, gap, pad = 112, 64 / 6, 1.7, 40
    widths = [LETTERS[ch][0] * k for ch in numeral]
    text_width = sum(widths) + gap * k * (len(numeral) - 1)
    width = max(height, text_width + 2 * pad)
    right, top = 900, 124
    left = right - width
    x = left + (width - text_width) / 2
    paths = []
    for ch, w in zip(numeral, widths):
        paths.append(f'<path d="{LETTERS[ch][1]}" transform="translate({x:.1f} {top + 24}) '
                     f'scale({k:.3f})" stroke-width="{12 / k:.3f}"/>')
        x += w + gap * k
    return (
        f'<g filter="url(#shadow)"><rect x="{left:.1f}" y="{top}" width="{width:.1f}" '
        f'height="{height}" rx="{height / 2}" fill="#ff3b30"/></g>'
        f'<rect x="{left + 3:.1f}" y="{top + 3}" width="{width - 6:.1f}" height="{height - 6}" '
        f'rx="{height / 2 - 3}" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width="4"/>'
        '<g fill="none" stroke="#fff" stroke-linecap="round" stroke-linejoin="round">'
        + "".join(paths) + "</g>"
    )


def main():
    number, out = int(sys.argv[1]), pathlib.Path(sys.argv[2]).resolve()
    svg = SOURCE.read_text().replace("</svg>", badge(roman(number)) + "\n</svg>")
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        (tmp / "icon.svg").write_text(svg)
        subprocess.run(["qlmanage", "-t", "-s", "1024", "-o", str(tmp), str(tmp / "icon.svg")],
                       check=True, capture_output=True)
        master = tmp / "icon.svg.png"
        iconset = tmp / "S-IDE.iconset"
        iconset.mkdir()
        for size in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                px = size * scale
                name = f"icon_{size}x{size}{'@2x' if scale == 2 else ''}.png"
                if px == 1024:
                    shutil.copy(master, iconset / name)
                else:
                    subprocess.run(["sips", "-z", str(px), str(px), str(master), "--out",
                                    str(iconset / name)], check=True, capture_output=True)
        subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(out)], check=True)
        if "--png" in sys.argv:
            shutil.copy(master, out.with_suffix(".png"))
    print(f"Icono {roman(number)} en {out}")


if __name__ == "__main__":
    main()
