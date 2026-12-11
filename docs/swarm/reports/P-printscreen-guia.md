# P — Guía manual de Impr Pant (Recortes)

## Alcance

- Documentación únicamente: se añadió la sección «Impr Pant asignado a Recortes
  (guía manual)» al final de `docs/pruebas.md` y se creó este informe.
- No se tocaron código, `docs/plan.md` ni `docs/swarm-status.md`.
- No se escribió el registro ni se cambió ningún ajuste de Windows. Solo
  consultas de lectura (`reg query`) y un sondeo temporal de `RegisterHotKey`
  en un proceso aparte que se dio de baja de inmediato, sin Capturador abierto.

## Medido en este equipo

Windows 11 build **26300.9974** (`DisplayVersion` 26H2; `ProductName` conserva
la cadena «Windows 10 Pro»).

| Comprobación | Resultado |
|---|---|
| `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled` | ausente (`reg query` sin valor) |
| `HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer\MakePrintScreenKeyYieldable` | ausente |
| `RegisterHotKey(0, id, MOD_NOREPEAT, VK_SNAPSHOT)` | éxito |
| `RegisterHotKey(0, id, MOD_CONTROL\|MOD_ALT, VK_X)` | éxito |
| `RegisterHotKey(0, id, MOD_CONTROL\|MOD_SHIFT, VK_X)` | rechazado, error 1409 |

Interpretación: Windows 11 entrega Impr Pant a Recortes por el ajuste de
usuario (ausente = activado), aunque `RegisterHotKey` acepte `VK_SNAPSHOT`.
El éxito del registro no demuestra entrega. La disponibilidad de atajos es
del momento del sondeo.

## Añadido a `docs/pruebas.md`

- Causa medida, con la tabla anterior y la distinción entre valor de usuario y
  política de equipo.
- Comandos `reg query` de solo lectura e interpretación de ausente / `0x0` /
  `0x1`.
- Seis pasos manuales: aviso del panel, botón «Usar Capturador para Impr Pant»
  + confirmación, verificación de `0` y del valor previo, cierre de
  sesión/reinicio, prueba física desde otra app y reversión desde Ajustes
  (borrar si no existía).
- Política en `0` = bloqueada: no se toca; usar `Ctrl+Alt+X`, probado libre.
- Fallback en **Ajustes → Atajos**, con el dato de que `Ctrl+Mayús+X` estaba
  ocupado y `Ctrl+Alt+X` no.
- Lista de lo que no se automatiza: pulsación física, cierre de sesión,
  diálogos nativos y confirmación de entrega.
- Nota «Estado en este árbol»: `src/printscreen.rs` existe con pruebas puras,
  pero `main.rs` no declara `mod printscreen;` ni hay botón cableado; los
  pasos 2, 3 y 6 describen el flujo previsto y no se ejecutaron.

## No verificado

- El flujo físico completo (pulsar Impr Pant y ver el selector) **no** se
  probó; el documento no lo declara probado.
- Los pasos 2, 3 y 6 dependen de un cableado que no está en este árbol; no se
  ejecutaron ni se comprobó la persistencia del valor previo.
- El cierre/reapertura de sesión y los diálogos nativos no se abrieron.
- El error 1409 indica que otro proceso tenía `Ctrl+Mayús+X` en ese momento;
  no se identificó cuál.