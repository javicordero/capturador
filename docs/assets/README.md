# Assets de documentación

## `capturador-header-{light,dark}.png`

Icono de cabecera de los README públicos, generado con
`python packaging/icons/build-icons.py` desde
`packaging/icons/capturador-36x32.png` (36×32, escala 6× con vecino más
próximo, lienzo 256×256). El glifo no se recolorea ni se rediseña: solo se
escala y se centra.

- `capturador-header-light.png`: **sin placa**. Se sirve en el tema claro de
  GitHub (`#FFFFFF`), donde el cuerpo oscuro del glifo contrasta 15,52:1.
- `capturador-header-dark.png`: **con placa** `#FCFBF8` (fondo claro de la
  propia paleta del panel). Se sirve en el tema oscuro de GitHub (`#0D1117`),
  donde el cuerpo del glifo solo llega a 1,22:1 y casi desaparece; sobre la
  placa sube a 15,00:1, y la placa misma contrasta 18,29:1 con el fondo.

Los README eligen la variante con `<picture>` y
`prefers-color-scheme: dark`. La placa es **solo presentación**: no forma
parte del binario ni de la aplicación.

### Medición (2026-12-12)

Contraste WCAG por píxel del glifo, compuesto con su alfa sobre el fondo local
(placa si existe; si no, el fondo de la página), a escala 6×:

| Tema | Variante | Mediana | Media | Área < 3:1 |
|---|---|---|---|---|
| claro `#FFFFFF` | sin placa | 9,13 | 10,72 | 27,1 % |
| claro `#FFFFFF` | con placa | 8,82 | 10,36 | 27,1 % |
| oscuro `#0D1117` | sin placa | 2,07 | 4,92 | 68,1 % |
| oscuro `#0D1117` | con placa | 8,82 | 10,36 | 27,1 % |

En claro la placa apenas difiere del fondo (1,03:1), así que no aporta nada y
se omite. El resto de píxeles por debajo de 3:1 son los detalles claros del
glifo (`#F5F7FA`, `#ECEEF4`) sobre fondo claro (1,04–1,16:1), inherentes al
dibujo de dos tonos; corregirlos exigiría recolorear, que está prohibido.
