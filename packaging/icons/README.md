# Iconos de Capturador

Fuente única y derivados. El dibujo es el **icono oficial publicado** por el
repositorio compartido de guías de Rune Desktop; no se rediseña, no se
recolorea y no se retoca ningún píxel.

## Origen

- `capturador-36x32.png`: 36 × 32 px, PNG RGBA.
- Copia byte a byte de `iconos/capturador/icon.png` del repositorio
  `rune-desktop-guidelines` (la misma imagen que publica la web en
  `public/projects/capturador.png`; ambas copias se compararon por SHA-256).
- SHA-256:
  `6e2b598584fd88ab6fc5dda18b7f1f2807541f7ae73543759fcaf0a8ce87e800`
- Ficha de la aplicación: `paletas/capturador.md` del repositorio de guías.

No se guarda ninguna ruta local en este documento: el archivo versionado aquí
es la fuente de verdad y el script no necesita el repositorio de guías.

## Generación

```powershell
python packaging\icons\build-icons.py
```

Requiere Python 3 y Pillow. El script:

1. Comprueba el SHA-256 de `capturador-36x32.png` y falla si no coincide.
2. Centra el dibujo completo en un lienzo cuadrado transparente, sin recortar
   su margen, conservando la proporción 36:32.
3. Escala con **vecino más próximo** (sin suavizado) y escribe los derivados.
4. Es idempotente: solo reescribe un archivo si cambian sus bytes.

### Encuadre y factor por tamaño

El original mide 36 × 32. Para cada lienzo N × N la escala es exacta al ancho
(`N / 36`), la altura es `round(32 · N / 36)` y el dibujo se centra con
relleno transparente. Ninguno de los tamaños pedidos (16, 20, 24, 32, 40, 48,
64, 128, 256, 512) es múltiplo de 36: quedarse con el múltiplo entero inferior
mantendría el icono a 36 px en 40, 48 y 64 y rompería la progresión visual
entre tamaños. Por eso se usa el ajuste exacto con vecino más próximo, que no
mezcla colores; en 72, 144 y 288 el factor sí sería entero.

## Derivados versionados

| Ruta | Uso |
|---|---|
| `packaging/windows/capturador.ico` | Recurso del ejecutable Windows (16, 20, 24, 32, 40, 48, 64, 128, 256) |
| `packaging/linux/icons/hicolor/<N>x<N>/apps/capturador.png` | Iconos hicolor Linux (16, 24, 32, 48, 64, 128, 256, 512) |
| `packaging/linux/icons/capturador.svg` | La misma cuadrícula como rects, sin suavizar |
| `src/assets/tray-{16,24,32}.png` | Bandeja (embebidos con `include_bytes!`) |
| `src/assets/app-icon-256.png` | Icono de ventana (`rune::set_app_icon`) |
| `docs/assets/capturador-header-light.png` | Cabecera de los README en tema claro: el glifo sin placa |
| `docs/assets/capturador-header-dark.png` | Cabecera en tema oscuro: el glifo sobre una placa neutra `#FCFBF8` (solo presentación, el dibujo no se toca) |

No edites los derivados a mano: se regeneran desde el PNG oficial con el
script. `packaging/windows/capturador.rc` compila el `.ico` como recurso del
ejecutable mediante `build.rs` y `rc.exe` (Windows SDK).
