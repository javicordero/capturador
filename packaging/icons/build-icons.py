#!/usr/bin/env python3
"""Genera todos los iconos derivados del PNG oficial de Capturador.

Fuente única: packaging/icons/capturador-36x32.png (36x32 RGBA, copia byte a
byte del icono publicado por el repositorio de guías de Rune Desktop). El
dibujo no se toca: solo se centra en un lienzo cuadrado transparente y se
escala con vecino más próximo.

Salidas:
  - packaging/windows/capturador.ico          (16..256, 32 bpp)
  - packaging/linux/icons/hicolor/<N>x<N>/apps/capturador.png (16..512)
  - packaging/linux/icons/capturador.svg      (misma cuadrícula, rects)
  - src/assets/tray-{16,24,32}.png            (bandeja, embebidos con include_bytes!)
  - src/assets/app-icon-256.png               (icono de ventana, rune::set_app_icon)
  - docs/assets/capturador-header-light.png   (cabecera del README en tema claro:
                                              glifo sin placa)
  - docs/assets/capturador-header-dark.png    (tema oscuro: glifo sobre placa neutra;
                                              solo fondo, el glifo no se retoca)

Uso: python packaging/icons/build-icons.py
Requiere Pillow. Es idempotente: solo reescribe un archivo si cambian sus bytes.
"""

from __future__ import annotations

import hashlib
import io
import struct
import sys
from pathlib import Path

from PIL import Image, ImageDraw, __version__ as pillow_version

REPO = Path(__file__).resolve().parents[2]
SOURCE = REPO / "packaging" / "icons" / "capturador-36x32.png"
SOURCE_SHA256 = "6e2b598584fd88ab6fc5dda18b7f1f2807541f7ae73543759fcaf0a8ce87e800"
SOURCE_SIZE = (36, 32)

ICO = REPO / "packaging" / "windows" / "capturador.ico"
ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
HICOLOR = REPO / "packaging" / "linux" / "icons" / "hicolor"
HICOLOR_SIZES = (16, 24, 32, 48, 64, 128, 256, 512)
SVG = REPO / "packaging" / "linux" / "icons" / "capturador.svg"
ASSETS = REPO / "src" / "assets"
TRAY_SIZES = (16, 24, 32)
APP_ICON_SIZE = 256
# Cabecera del README: el glifo es pixel art oscuro con transparencia y se
# perdería sobre el fondo oscuro de GitHub. Se presenta sobre una placa neutra
# del propio fondo claro del panel (#FCFBF8, src/panel_theme.rs) sin retocar
# ningún píxel del dibujo: solo se escala con vecino más próximo y se centra.
HEADER_LIGHT = REPO / "docs" / "assets" / "capturador-header-light.png"
HEADER_DARK = REPO / "docs" / "assets" / "capturador-header-dark.png"
HEADER_SIZE = 256
HEADER_RADIUS = 48
HEADER_ICON_SCALE = 6
HEADER_PLATE = (252, 251, 248, 255)


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def load_source() -> Image.Image:
    raw = SOURCE.read_bytes()
    digest = sha256(raw)
    if digest != SOURCE_SHA256:
        sys.exit(
            f"{SOURCE}: SHA-256 {digest} != {SOURCE_SHA256}; "
            "el icono oficial cambió o el archivo no es el publicado"
        )
    image = Image.open(io.BytesIO(raw))
    if image.size != SOURCE_SIZE or image.mode != "RGBA":
        sys.exit(f"{SOURCE}: se esperaba {SOURCE_SIZE} RGBA, no {image.size} {image.mode}")
    image.load()
    return image


def square(image: Image.Image, size: int) -> Image.Image:
    """Centra el dibujo completo en un lienzo size x size transparente.

    La escala es exacta al ancho (factor size/36) con vecino más próximo; la
    altura conserva la proporción 36:32 y se redondea al píxel entero. No se
    recorta el margen transparente del original: el dibujo entero se conserva.
    """
    width = size
    height = max(1, round(image.height * size / image.width))
    if height > size:  # no ocurre con 36x32, pero deja el invariante explícito
        width = max(1, round(image.width * size / image.height))
        height = size
    scaled = image.resize((width, height), Image.Resampling.NEAREST)
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    canvas.paste(scaled, ((size - width) // 2, (size - height) // 2))
    return canvas


def header(image: Image.Image, plate: bool) -> Image.Image:
    """Icono oficial centrado, con placa neutra opcional, para la cabecera.

    Sin placa sirve para el tema claro de GitHub, donde el glifo oscuro ya
    contrasta sobre blanco. Con placa, para el oscuro: el cuerpo del glifo se
    perdería sobre #0D1117. La placa no retoca el dibujo.
    """
    canvas = Image.new("RGBA", (HEADER_SIZE, HEADER_SIZE), (0, 0, 0, 0))
    if plate:
        ImageDraw.Draw(canvas).rounded_rectangle(
            (0, 0, HEADER_SIZE - 1, HEADER_SIZE - 1),
            radius=HEADER_RADIUS,
            fill=HEADER_PLATE,
        )
    scaled = image.resize(
        (image.width * HEADER_ICON_SCALE, image.height * HEADER_ICON_SCALE),
        Image.Resampling.NEAREST,
    )
    canvas.paste(
        scaled,
        ((HEADER_SIZE - scaled.width) // 2, (HEADER_SIZE - scaled.height) // 2),
        scaled,
    )
    return canvas


def png_bytes(image: Image.Image) -> bytes:
    buffer = io.BytesIO()
    image.save(buffer, format="PNG")
    return buffer.getvalue()


def bmp_entry(image: Image.Image) -> bytes:
    """Entrada ICO clásica: BITMAPINFOHEADER + píxeles BGRA + máscara AND."""
    width, height = image.size
    pixels = image.load()
    rows = []
    for y in range(height - 1, -1, -1):
        row = bytearray()
        for x in range(width):
            r, g, b, a = pixels[x, y]
            row += bytes((b, g, r, a))
        rows.append(bytes(row))
    header = struct.pack(
        "<IiiHHIIiiII", 40, width, height * 2, 1, 32, 0, width * height * 4, 0, 0, 0, 0
    )
    mask_row = ((width + 31) // 32) * 4
    return header + b"".join(rows) + bytes(mask_row * height)


def ico_bytes(images: list[tuple[int, Image.Image]]) -> bytes:
    entries = []
    payloads = []
    offset = 6 + 16 * len(images)
    for size, image in images:
        # PNG solo para 256 (compatible con Inno Setup y Explorer); el resto
        # en BMP 32 bpp para que cualquier cargador de iconos lo lea.
        payload = png_bytes(image) if size == 256 else bmp_entry(image)
        dimension = 0 if size >= 256 else size
        entries.append(
            struct.pack(
                "<BBBBHHII", dimension, dimension, 0, 0, 1, 32, len(payload), offset
            )
        )
        payloads.append(payload)
        offset += len(payload)
    return struct.pack("<HHH", 0, 1, len(images)) + b"".join(entries) + b"".join(payloads)


def svg_text(image: Image.Image) -> str:
    """Misma cuadrícula del PNG: un rect por tramo horizontal de color exacto."""
    width, height = image.size
    pixels = image.load()
    lines = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
        f'viewBox="0 0 {width} {height}" shape-rendering="crispEdges" '
        'role="img" aria-label="Capturador">',
        "  <title>Capturador</title>",
    ]
    for y in range(height):
        x = 0
        while x < width:
            r, g, b, a = pixels[x, y]
            if a == 0:
                x += 1
                continue
            run = 1
            while x + run < width and pixels[x + run, y] == (r, g, b, a):
                run += 1
            opacity = "" if a == 255 else f' fill-opacity="{a / 255:.3f}"'
            lines.append(
                f'  <rect x="{x}" y="{y}" width="{run}" height="1" '
                f'fill="#{r:02X}{g:02X}{b:02X}"{opacity}/>'
            )
            x += run
    lines.append("</svg>")
    return "\n".join(lines) + "\n"


def write(path: Path, data: bytes) -> bool:
    if path.exists() and path.read_bytes() == data:
        return False
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return True


def main() -> None:
    source = load_source()
    print(f"fuente: {SOURCE.relative_to(REPO)} ({source.width}x{source.height})")
    print(f"Pillow {pillow_version}")

    changed = 0
    ico_images = [(size, square(source, size)) for size in ICO_SIZES]
    changed += write(ICO, ico_bytes(ico_images))

    for size in HICOLOR_SIZES:
        path = HICOLOR / f"{size}x{size}" / "apps" / "capturador.png"
        changed += write(path, png_bytes(square(source, size)))

    changed += write(SVG, svg_text(source).encode("utf-8"))

    for size in TRAY_SIZES:
        changed += write(ASSETS / f"tray-{size}.png", png_bytes(square(source, size)))

    changed += write(
        ASSETS / "app-icon-256.png", png_bytes(square(source, APP_ICON_SIZE))
    )

    changed += write(HEADER_LIGHT, png_bytes(header(source, plate=False)))
    changed += write(HEADER_DARK, png_bytes(header(source, plate=True)))

    print(f"{changed} archivo(s) actualizados; el resto ya estaban al día")


if __name__ == "__main__":
    main()
