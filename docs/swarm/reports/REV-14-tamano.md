# REV-14 · Tamaño de nuestras capturas frente a las de Windows

Revisión de solo lectura (2026-12-09). No se tocó código del repositorio; este
informe es el único archivo escrito en él. Las mediciones viven en
`%TEMP%\opencode\rev14` (`results.csv`, `windows-encoders.csv`, `levels*.csv`).

**Conclusión.** Nuestro PNG pesa 1,7-2× más que el de Windows en UI real y
3,3× en texto a 1080p, porque codificamos en `Fast` (fdeflate) y en RGBA con
alfa siempre opaco. Pasar a nivel 3 + RGB8 recorta 72 % en texto, 12-24 % en
foto y 32-44 % en capturas reales; el coste es 89 ms a 1080p foto (frente a
12 ms). Es una mejora clara y cabe en un cambio de dos líneas.

## Método (medido, no estimado)

- **No se pilotó Capturador**: el recuadro y la app exigen inyección de
  entrada, prohibida en el encargo, y el modo demo no ejercita el codificador
  de captura. Se reprodujo su codificador exacto en un arnés Rust fuera del
  repo (`image 0.25.10`, `PngEncoder::new` = `Fast` + `Adaptive` + `Rgba8`,
  igual que `batch.rs:189-190`). Solo se compiló ese arnés, nunca el repo.
- **Contenido**: foto = recorte nativo sin escalar del fondo de Windows
  (3840×2400) a 800×600, 1920×1080 y 3840×2160; texto = página densa de
  `docs/plan.md` + `docs/pruebas.md` renderizada con GDI+ a cada resolución;
  control real = `docs/capturas/real/panel-antes.png` y `ajustes.png`. Todo es
  opaco (alfa 255), como la captura real (`capture.rs:710`).
- **Lado Windows**: GDI+ (`System.Drawing`) y WIC (`PngBitmapEncoder`) sobre los
  mismos píxeles, en memoria; sin Recortes ni entrada simulada.
- **Límites**: esta pantalla es 1080p; el texto 4K es una página renderizada a
  3840×2160, no una captura de pantalla (la foto 4K sí es nativa). Tiempos =
  mediana de 3-7 codificaciones en release, sin captura ni disco; en esta VM la
  varianza es alta en 4K (44-67 ms para el mismo caso), así que son
  orientativos.

## 1. Medición pareada (bytes · B/px · ms de codificación)

| Escenario | píxeles | Hoy: Fast RGBA | GDI+ 32bpp | WIC Bgr32 | L3+Adaptive RGB | Ahorro |
|---|---:|---:|---:|---:|---:|---:|
| texto 800×600 | 480 000 | 152 039 · 0,32 · 1,2 | 45 173 | 44 190 | 43 613 · 0,09 · 4,2 | −71 % |
| texto 1080p | 2 073 600 | 354 877 · 0,17 · 5,7 | 107 369 | 102 367 | 99 697 · 0,05 · 18,9 | −72 % |
| texto 4K | 8 294 400 | 840 556 · 0,10 · 21,4 | 266 009 | 232 007 | 220 354 · 0,03 · 80,5 | −74 % |
| foto 800×600 | 480 000 | 432 458 · 0,90 · 2,6 | 427 587 | 359 438 | 376 106 · 0,78 · 21,1 | −13 % |
| foto 1080p | 2 073 600 | 1 995 439 · 0,96 · 12,2 | 2 172 253 | 1 713 614 | 1 745 659 · 0,84 · 88,8 | −13 % |
| foto 4K | 8 294 400 | 6 303 975 · 0,76 · 44-67 | 6 192 413 | 4 726 389 | 4 811 131 · 0,58 · 328 | −24 % |
| UI real panel | 2 967 406 | 472 192 · 0,16 · 4 | 237 114 | 282 250 | 266 572 · 0,09 · 24,5 | −44 % |
| UI real ajustes | 1 685 416 | 216 380 · 0,13 · 2,6 | 125 751 | 158 718 | 146 330 · 0,09 · 14,3 | −32 % |

GDI+ 24bpp queda 5-10 % por debajo de GDI+ 32bpp; WIC en RGBA queda entre
ambos. En foto 1080p/4K nuestro PNG actual ya gana a GDI+ pero pierde contra
WIC; en texto y UI pierde contra ambos.

## 2. Variantes medidas (bytes · ms release)

| Variante | texto 1080p | foto 1080p | foto 4K |
|---|---:|---:|---:|
| Fast+Adaptive RGBA (hoy) | 354 877 · 5,7 | 1 995 439 · 12 | 6 303 975 · 45 |
| Fast+Adaptive RGB8 | 325 744 · 3,9 | 1 727 781 · 10 | 5 536 744 · 38 |
| Level(1)+Adaptive RGB8 | 159 199 · 7,4 | 2 069 127 · 28 | 6 090 204 · 120 |
| Level(3)+Adaptive RGB8 | 99 697 · 18,9 | 1 745 659 · 89 | 4 811 131 · 328 |
| Default+Adaptive RGB8 | 98 169 · 30 | 1 638 378 · 355 | 4 518 105 · 1 103 |
| Default+Adaptive RGBA8 | 133 375 · 38 | 1 827 513 · 353 | 4 963 842 · 1 230 |
| Best+Adaptive RGB8 | 97 562 · 45 | 1 585 870 · 943 | 4 307 873 · 3 064 |

El filtro adaptativo ya es el bueno (Paeth empeora texto: 111 300 vs 98 169 en
Balanced RGB). Best no mejora el texto frente a Balanced y solo gana 4-10 % en
foto a 3-4× tiempo; Level(1) apenas ahorra en foto.

## 3. Diagnóstico del sobrepeso

1. **Nivel y backend**: `batch.rs:189-190` usa `PngEncoder::new(...)`, que en
   `image 0.25.10` es `CompressionType::Fast` (fdeflate) + `FilterType::Adaptive`
   + RGBA8. fdeflate es rápido pero comprime mucho peor que el zlib de
   GDI+/WIC.
2. **RGBA con alfa opaco**: `bgra_to_rgba` fuerza `A=255` (`capture.rs:710`) y
   `crop_bgra_to_rgba` (`capture.rs:585`) no genera alfa real; aun así se
   codifica color type 6. El plano A es el 25 % de los bytes crudos y empeora
   la compresión; Windows escribe color type 2 (24 bpp) con contenido opaco.
3. **Sin metadatos ni doble codificación**: el PNG propio es IHDR(13) + un
   IDAT + IEND, profundidad 8 (verificado decodificando nuestras salidas). Se
   codifica una sola vez; el portapapeles copia el archivo verbatim
   (`clipboard.rs:302`) y solo lo decodifica para CF_DIBV5/CF_DIB
   (`clipboard.rs:291-311`); «Guardar como» y autoguardado copian verbatim
   (`save_flow.rs:512-515`, `batch.rs:330`, `autosave.rs:94`). El editor sí
   recodifica al cargar (`edit_engine.rs:503`) y en cada render/export
   (`edit_engine.rs:665-677`, `editor.rs:373`), pero no agranda la captura.
4. **Copia BGRA→RGBA**: conversión necesaria (PNG no tiene BGRA); no es
   sobrepeso de tamaño.

## 4. Cambio mínimo propuesto (NO implementado)

En `batch.rs:189-190`, sustituir la llamada actual por
`PngEncoder::new_with_quality(&mut writer, CompressionType::Level(3), FilterType::Adaptive)`
y, si todos los píxeles son opacos (`rgba.chunks_exact(4).all(|p| p[3] == 255)`,
hoy siempre), pasar un buffer RGB sin alfa con `ExtendedColorType::Rgb8`; si
no, mantener RGBA. Alternativa de una línea: `CompressionType::Default`
(máximo ahorro de texto, 4× más tiempo en foto). El mismo helper serviría para
`edit_engine.rs:2353`, `panel_thumbs.rs:200` e `history_runtime.rs:1214`, pero
el cambio mínimo medido es el de captura.

**Pruebas exigidas**: (1) PNG decodificado **idéntico píxel a píxel** (RGBA con
alfa 255) contra la fuente, en texto y foto a 800×600/1080p/4K; ya verificado
para las variantes propuestas con el arnés. (2) Portapapeles: el PNG publicado
son los bytes del archivo y CF_DIBV5/CF_DIB decodifican a los mismos píxeles,
más pegado manual en Paint/Notepad. (3) Tiempo de guardado: texto 1080p
< 100 ms y foto 4K < 1,5 s en release, sin bloquear la UI (la codificación ya
corre en el hilo `capturador-capture`, `ui.rs:2243`). (4) `cargo test --locked`
sin cambios de comportamiento.

**Riesgo**: en build **debug** (la única que hoy se compila; release está
bloqueado) el codificador actual ya tarda ~1 s a 1080p y Balanced ~2,5 s
(medido); Level(3) queda en medio. Validar también en debug o aceptar ese
coste en el hilo worker.

## 5. ¿Otro formato en Ajustes? (solo recomendación)

No ahora. PNG sin pérdida es lo correcto para texto/UI y para el portapapeles
(CF_DIB/DIBV5 exigen píxeles exactos); JPEG/WebP con pérdida estropearían el
texto y romperían la copia exacta. El arreglo del codificador ya da −72 % en
texto y −12-24 % en foto, más que lo que añadiría un segundo formato sin
pérdida. Si algún día se ofrece, que sea solo para **guardar fotos** (JPEG de
calidad alta o WebP con pérdida), etiquetado «con pérdida», nunca para el
portapapeles, el historial ni el editor.