# Assets de documentación

## `capturador-header-light.png`

Icono de cabecera de los README públicos (inglés y español) en **ambos temas**.
Se genera con `python packaging/icons/build-icons.py` desde
`packaging/icons/capturador-36x32.png` (36×32; escala 6× con vecino más próximo;
lienzo 256×256 transparente). El glifo no se recolorea ni se rediseña: solo se
escala y se centra. **No lleva placa**, ni en tema claro ni en oscuro.

El sufijo `-light` es histórico: nació cuando la cabecera cambiaba de variante
con `prefers-color-scheme`. Hoy `README.md` y `README.es.md` sirven este único
PNG con un `<img>` normal en los dos temas. El renombrado a un nombre neutro
(por ejemplo `capturador-header.png`) queda pendiente y debe coordinarse con la
ficha `projects/capturador/identity/palette.md` del repositorio de guías, que puede referenciar la
ruta actual; renombrarlo aquí sin esa coordinación crearía una incoherencia.

La cabecera es **solo presentación**: el asset no forma parte del binario ni de
la aplicación.

### Medición (2026-12-12)

Contraste WCAG por píxel del glifo, compuesto con su alfa sobre el fondo de la
página, a escala 6×:

| Fondo | Mediana | Media | Área < 3:1 |
|---|---:|---:|---:|
| claro `#FFFFFF` | 9,13 | 10,72 | 27,1 % |
| oscuro `#0D1117` | 2,07 | 4,92 | 68,1 % |

Ratios por color contra cada fondo (fórmula de luminancia relativa WCAG 2.x):

| Color | Papel en el dibujo | vs `#FFFFFF` | vs `#0D1117` |
|---|---|---:|---:|
| `#1F2430` | cuerpo | 15,52 | **1,22** |
| `#11131A` | sombras del cuerpo | 18,55 | **1,02** |
| `#ECEEF4` | detalles claros / aro | **1,16** | 16,31 |
| `#F5F7FA` | brillo | **1,07** | 17,63 |
| `#73353B` | bandas granate | 9,13 | **2,07** |
| `#BE2035` | acento | 6,09 | 3,11 |
| `#FF6868` | acento | **2,83** | 6,70 |
| `#FF8480` | acento | **2,37** | 7,99 |

En claro el dibujo se lee bien: el 27,1 % por debajo de 3:1 son precisamente las
luces del propio dibujo (`#ECEEF4`, `#F5F7FA`) sobre blanco, inherentes al pixel
art de dos tonos. En oscuro se invierte: lo que desaparece es el cuerpo y sus
sombras, la mitad del arte.

## Decisión: cabecera sin placa en ambos temas

Se sirve el glifo **sin placa** en tema claro y oscuro por **decisión estética
del autor**, aceptando el coste de contraste medido.

- En oscuro (`#0D1117`) el cuerpo (`#1F2430`, 27,8 % del arte) queda a **1,22:1**
  y las sombras (`#11131A`, 21,5 %) a **1,02:1**: el 68,1 % del área no alcanza
  el umbral 3:1 de WCAG 1.4.11 para objetos gráficos. Los detalles claros sí
  contrastan (16,31:1 y 17,63:1).
- En claro (`#FFFFFF`) el resultado es aceptable para el dibujo: mediana 9,13 y
  27,1 % del área por debajo de 3:1, que son las luces del glifo.

Es una **excepción documentada** a la norma de `mypc-engineering` (placa
condicional cuando el glifo no alcanza contraste suficiente sobre el fondo). La
norma común **no se modifica** por este caso: la excepción vive aquí y no cambia
el criterio para otros proyectos. La ficha `projects/capturador/identity/palette.md` del
repositorio de guías queda **pendiente de actualizar por su dueño**; desde este
repositorio no hay acceso a ella.

### Uso en la aplicación

La cabecera del panel usa el mismo glifo oficial **sin placa**, no el PNG de
documentación: embebe `src/assets/tray-32.png` con `include_bytes!`,
lo decodifica una sola vez por hilo de UI y lo pinta a 16×16 pt con
`El::pixels_fit`/`SurfaceFit::Fit` (elemento `panel-brand`). `tray-32.png` deriva
del mismo maestro `packaging/icons/capturador-36x32.png`. El asset
`capturador-header-light.png` sigue siendo **solo presentación** para los
README públicos y no forma parte del binario.

### Reversión

Si se quiere volver a la presentación con placa o probar el halo, sin recolorear
el glifo:

- **Variante B (placa):** lienzo 256×256; placa `#FCFBF8` con radio 48 pintada
  antes del glifo; glifo a escala 6× con vecino más próximo y centrado. Son los
  valores originales de `header()`; el asset resultante se serviría solo en tema
  oscuro con `<picture>` y `prefers-color-scheme: dark`.
- **Variante C (halo):** halo derivado del canal alfa del asset de 256
  (dilatación de 6 px), color `#9198A1`, pintado **debajo** del glifo. No toca
  ningún píxel del dibujo: mantiene el borde de la silueta a 6,50:1 sobre
  `#0D1117`, pero el cuerpo sigue a 1,22:1 en su relleno.

Ninguna de las dos se versiona hoy. Ambas se regeneran desde el maestro con el
SHA-256 fijado en `build-icons.py`.
