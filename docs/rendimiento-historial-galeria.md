# Historial y galería: mediciones locales en Windows

Catálogo común: [capturador-windows](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows.json) (importación) y
[capturador-windows-gallery](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-gallery.json) (selección).

Datos sintéticos, compilación release. Tiempos de referencia de esta máquina,
no umbrales de CI. La medición ampliada actual del banco headless está en
[rendimiento-windows.md](rendimiento-windows.md).

| Operación | Antes | Después |
|---|---:|---:|
| Importar PNG 4K de 756 595 bytes al historial | 14,0 ms | 12,6 ms |
| Selección por frame, 5000 ítems, uno seleccionado | 12,23 µs | 6,27 µs |
| Selección por frame, 5000 ítems, todos seleccionados | 434,25 µs | 87,73 µs |

**Historial.** Mediana de cinco ejecuciones por versión (36d077c y 57e8ad2).
Rangos: 13,8–15,5 y 12,3–13,9 ms. Incluye verificación estructural, copia,
sincronización a disco e índice; la variación del disco afecta al resultado.
El CRC sigue siendo IEEE. La verificación de metadatos y limpieza usa un
búfer de hasta 64 KiB para los datos PNG. Es un límite del búfer, no una
medición de memoria del proceso. Restaurar sigue requiriendo los bytes.

**Galería.** Media de 500 iteraciones por caso. Solo mide la lógica de
selección de cabecera y barra, sin layout, GPU ni pintado. Para la referencia
en 6c07fdf se corrigió el banco antes de medir: una llamada a
`selected_ids`, reutilización en `target_id_in` y ambas direcciones de
`can_move`, como hacía la vista. El banco anterior reconstruía la selección
tres veces y atribuía clones que la vista ya no hacía. Desde 92f428b el banco
y la vista llaman a la misma función, `selection_summary`.

## Repetir las mediciones actuales

```powershell
1..5 | ForEach-Object { cargo test --release --locked history_import_4k -- --ignored --nocapture --test-threads=1 }
cargo test --release --locked gallery_frame_items -- --ignored --nocapture --test-threads=1
```
