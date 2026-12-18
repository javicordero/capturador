# Comparativa: icono de la cabecera del README en tema oscuro

Estudio para decidir si el icono del `<h1>` puede ir en tema oscuro **sin la placa
clara** que usa hoy `docs/assets/capturador-header-dark.png`.

El glifo no se recolorea ni se retoca en ninguna variante: solo se compone el asset
oficial sobre el fondo, exactamente como hace el navegador.

## Archivos

| Archivo | Qué muestra | Tamaño |
| --- | --- | --- |
| `icono-oscuro-sin-placa.png` | Variante **A**: glifo transparente sobre `#0D1117` | 2000×520, render 2× |
| `icono-oscuro-con-placa.png` | Variante **B**: placa `#FCFBF8` actual | 2000×520, render 2× |
| `icono-oscuro-comparativa.png` | A, B y C lado a lado, misma escala, con ratios | 2720×700 |
| `icono-oscuro-icono-solo.png` | Zoom 3× NEAREST del icono sobre `#0D1117` | 2680×1120 |

Cada cabecera incluye el `<h1>` centrado (icono de 64×64 CSS px + «Capturador»),
el subtítulo en negrita y el párrafo corto del README, sobre `#0D1117`.

## Cómo se ha renderizado

Se reproduce el tema oscuro de GitHub, no una aproximación libre:

- Lienzo `#0D1117`; texto `#E6EDF3`; enlaces `#4493F8`; borde inferior del `<h1>`
  `#3D444D`; color secundario `#9198A1`.
- `<h1>` a 32 px, peso 600, familia `-apple-system, "Segoe UI", …` → Segoe UI
  Semibold (el sustituto real que usa GitHub en Windows).
- `<img width="64" align="middle">`: caja de 64×64 CSS px junto al título, con el
  ancho de un espacio real de la fuente entre ambos.
- Los assets A y B son la salida de `header()` de `packaging/icons/build-icons.py`
  (`plate=False` y `plate=True`) y se comprobó que coinciden píxel a píxel con
  `docs/assets/capturador-header-light.png` y `docs/assets/capturador-header-dark.png`.

**Escala y pixel art.** El PNG se renderiza a 2× (DPR 2): el asset de 256 px baja a
128 px con filtro de caja 2:1. Como los bloques del asset miden 6×6 y están
alineados en coordenadas pares (glifo en `+20,+32`), cada bloque cae en un 3×3
uniforme: el resultado es exacto, sin mezcla de colores. Se verificó píxel a píxel:
**0 discrepancias** en los 36×32 píxeles de arte de A y B. A 64 px CSS con DPR 1 el
navegador también interpola: la reducción 256→64 es 4:1, pero cada bloque de arte de
6 px cae en 1.5 px de dispositivo, así que el pixel art sale suave. Con DPR 2 cada
bloque cae en 3 px exactos; ese es el caso que conserva el pixel art nítido y el que
se muestra.

## Paleta real del glifo

Extraída del maestro `packaging/icons/capturador-36x32.png` (36×32 RGBA, 634
píxeles opacos). Agrupada por función en el dibujo:

| Grupo | Color | Píxeles | % del arte | vs `#0D1117` | vs placa `#FCFBF8` |
| --- | --- | ---: | ---: | ---: | ---: |
| Cuerpo | `#1F2430` | 176 | 27.8 % | **1.22:1** | 15.00:1 |
| Cuerpo (sombras) | `#11131A` | 136 | 21.5 % | **1.02:1** | 17.93:1 |
| Detalles claros / aro | `#ECEEF4` | 108 | 17.0 % | 16.31:1 | **1.12:1** |
| Detalles claros (brillo) | `#F5F7FA` | 21 | 3.3 % | 17.63:1 | **1.04:1** |
| Bandas granate | `#73353B` | 120 | 18.9 % | **2.07:1** | 8.82:1 |
| Acento | `#BE2035` | 30 | 4.7 % | 3.11:1 | 5.89:1 |
| Acento | `#FF6868` | 39 | 6.2 % | 6.70:1 | **2.73:1** |
| Acento | `#FF8480` | 4 | 0.6 % | 7.99:1 | **2.29:1** |

El «aro» del objetivo y la tapa superior son `#ECEEF4`/`#F5F7FA`; las bandas
superior e inferior son `#73353B`; el acento es `#BE2035` con luces `#FF6868` y
`#FF8480`. Cuerpo y sombras suman el **49.2 %** del arte; los detalles claros, el
**20.3 %**.

Método: luminancia relativa WCAG 2.x sobre sRGB
(`L = 0.2126 R + 0.7152 G + 0.0722 B`, canales linealizados) y
`ratio = (L_claro + 0.05) / (L_oscuro + 0.05)`. Umbral de referencia: **3:1** para
objetos gráficos (WCAG 1.4.11).

## Contraste por variante

| Variante | Cadena medida | Ratio efectivo | Glifo ≥ 3:1 |
| --- | --- | ---: | ---: |
| **A** sin placa | cuerpo `#1F2430` vs `#0D1117` | **1.22:1** | 31.9 % |
| | sombras `#11131A` vs `#0D1117` | **1.02:1** | |
| | bandas `#73353B` vs `#0D1117` | **2.07:1** | |
| | **mínimo** | **1.02:1** | |
| **B** con placa | cuerpo vs placa | 15.00:1 | 72.9 % |
| | placa vs `#0D1117` | 18.29:1 | |
| | **mínimo de la cadena** | **15.00:1** | |
| **C** halo | halo `#9198A1` vs `#0D1117` | 6.50:1 | 31.9 % |
| | halo vs cuerpo | 5.33:1 | |
| | cuerpo vs `#0D1117` (relleno) | **1.22:1** | |

«Glifo ≥ 3:1» es la fracción de píxeles del dibujo (ponderada por área) que alcanza
3:1 contra su fondo inmediato; no cuenta el halo de C, que no forma parte del glifo.

### Qué significa cada número

- **A** es la prueba de que el problema es real y medible: el cuerpo y sus sombras
  —la mitad del dibujo— quedan a **1.22:1** y **1.02:1**, es decir, el color de la
  página. No es «poco contraste»: `#11131A` es literalmente indistinguible de
  `#0D1117`. Solo sobreviven las luces (16–18:1) y el acento; el 68.1 % de los
  píxeles queda por debajo de 3:1 y la cámara se lee como piezas sueltas flotando.
  Las bandas granate (18.9 % del arte) tampoco llegan al umbral (2.07:1).
- **B** invierte el problema: el cuerpo pasa a 15.00:1 y la placa a 18.29:1, así que
  la silueta se lee al instante. El coste medido es el otro 20 %: los detalles
  claros (`#ECEEF4`, `#F5F7FA`) quedan a **1.12:1** y **1.04:1** sobre la placa y se
  funden con ella, y `#FF6868`/`#FF8480` bajan a 2.73:1 y 2.29:1. La cámara
  conserva cuerpo, bandas y objetivo rojo, pero pierde la tapa plateada y el aro
  claro como formas separadas.
- **C** no recolorea nada: el halo se calcula dilatando 6 px el canal alfa del
  asset de 256 (1.5 CSS px) y pintándolo **debajo** del glifo, así que ni un píxel
  del dibujo cambia. Resuelve el borde (6.50:1 contra la página) pero no el relleno:
  el cuerpo sigue a 1.22:1 dentro de la silueta, y el 31.9 % de «glifo ≥ 3:1» no
  mejora. A tamaño real se lee como una pegatina con canto gris.

Se descartaron dos versiones de C antes de fijar esta: el halo en `#ECEEF4` (el
propio tono claro del glifo) da 16.31:1 contra el fondo pero 1.12:1 contra los
detalles, con lo que el aro y la tapa se funden con el contorno y la silueta se
vuelve un bloque blanco; el halo difuminado (glow) queda sucio a 64 px. El gris
`#9198A1` separa contorno y detalles (2.51:1 entre ambos) y sigue siendo visible
sobre la página.

## Comprobaciones ejecutadas

- A y B coinciden píxel a píxel con los assets versionados.
- 0 píxeles fuera del mapeo NEAREST esperado (36×32 píxeles de arte × 3×3 px de
  dispositivo, en ambas variantes).
- Caja del icono: 128×128 px de dispositivo = 64×64 CSS. El dibujo visible ocupa
  90×69 px (45×34.5 CSS) dentro de la caja; la placa de B ocupa los 64×64 completos.
- Cuerpo renderizado en A: `#1F2430` exacto, ratio medido sobre el PNG final 1.22:1.
- Placa renderizada en B: `#FCFBF8` exacta, 18.29:1 sobre `#0D1117`.
- Borde del `<h1>` de 1 px CSS (`#3D444D`) en el ancho del contenido; título
  `#E6EDF3`; enlace «Rune» `#4493F8`.

## Decisión

**Mantener la placa (B).** El argumento decisivo no es estético: sin placa, el 49.2 %
del arte —el cuerpo y sus sombras— cae a 1.02–1.22:1 sobre `#0D1117`, o sea, el
mismo color que la página, y solo el 31.9 % del dibujo supera 3:1. Con placa, el
72.9 % supera 3:1 y la silueta se identifica de inmediato a 64 px. La placa cuesta
que el 20.3 % de detalles claros se funda con el fondo, pero son luces y aro: el
cuerpo, las bandas y el objetivo rojo siguen intactos.

C es la única alternativa sin placa que mantiene la silueta legible, a cambio de un
canto gris de 1.5 CSS px que a tamaño real se lee como pegatina y de no arreglar el
relleno interior. Solo tiene sentido si el aspecto de «teja» de la placa resulta
inaceptable. A no es viable.

Nota: los scripts auxiliares de esta comparativa viven fuera del repositorio; se
regeneran con `header()` de `build-icons.py` para A y B, la dilatación alfa descrita
para C y el render a 2× con Segoe UI y los tokens de GitHub citados arriba.