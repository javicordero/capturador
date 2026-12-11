# ISS-PS-01 — Impr Pant en el instalador (decisión reiterada del usuario)

## Resumen

- Sustituido el diseño anterior (casilla + guardar/restaurar el valor previo): ahora
  `[Registry]` escribe el ajuste **sin condición** y el desinstalador **elimina el valor**.
- No se añade ninguna tarea a `[Tasks]` ni lógica nueva a `[Code]`.
- No se compiló con ISCC, no se ejecutó el instalador y no se tocó el registro real.

## Decisión aplicada

1. `[Registry]` incondicional: `HKCU\Control Panel\Keyboard`,
   DWORD `PrintScreenKeyForSnippingEnabled` = `0`, al instalar.
2. Flag de Inno `uninsdeletevalue`: al desinstalar se elimina el valor y Windows
   vuelve a su comportamiento por defecto (Recortes toma Impr Pant).
3. El instalador **no** guarda ni restaura el valor previo. La reversión exacta
   (valor previo incluido «no existía», con confirmación) vive en la app, en otro
   archivo; este worker no la toca.
4. Sin `[Tasks]` nueva: el ajuste no es opcional.

## Cambios en `packaging/capturador.iss` (único archivo de código tocado)

- **Líneas 125-131**: sección `[Registry]` nueva, entre `[Run]` y `[Code]`.
  La entrada está en la **línea 131**:

  ```iss
  Root: HKCU; Subkey: "Control Panel\Keyboard"; ValueType: dword; ValueName: "PrintScreenKeyForSnippingEnabled"; ValueData: "0"; Flags: uninsdeletevalue
  ```

- Cabecera del script y comentario de Impr Pant actualizados: ya no afirman que el
  instalador no escribe preferencias de Windows.
- Texto de la página de guía (`PrintScreenGuide`, en `[Code]`) y subtítulo
  actualizados: explican que el instalador desactiva el interruptor y que
  desinstalar elimina el valor; se ofrece revertir desde Ajustes de Capturador o
  desde Configuración → Accesibilidad → Teclado.
- `[Code]` **no** gana lógica de registro: sigue solo con `ShouldSkipPage` y el
  borrado condicional de `Run\Capturador` al desinstalar.

## Flujo instalación / desinstalación

- **Instalar:** tras copiar archivos, Inno procesa `[Registry]` y escribe el DWORD
  `0` para la cuenta que instala. Es `HKCU`, escribible sin UAC con
  `PrivilegesRequired=lowest`; no hay `HKLM` ni elevación. No se guarda estado.
- **Desinstalar:** el desinstalador borra el valor (`uninsdeletevalue`). No borra
  la clave `Keyboard` ni otras valores. Windows aplica su defecto: Impr Pant
  vuelve a abrir Recortes.
- **Reinstalar/actualizar:** la entrada se reescribe a `0`; no hay estado previo
  que conservar.

## Validación estática ejecutada (sin ISCC)

- Secciones presentes y únicas: `[Setup] [Languages] [Tasks] [Files] [Icons] [Run] [Registry] [Code]`.
- Una sola entrada en `[Registry]`, con los seis campos
  `Root/Subkey/ValueType/ValueName/ValueData/Flags`; sin duplicados; comillas
  balanceadas (6).
- Sin `RegWrite*` en `[Code]`; `begin`/`end` cuadrados (6/6); solo los dos
  `RegQuery`/`RegDelete` preexistentes del valor `Run`.
- Codificación conservada: UTF-8 con BOM y fin de línea LF (el LF ya era un
  riesgo residual conocido del script).
- `uninsdeletevalue` es un flag válido de `[Registry]`; no requiere
  `uninsdeletekey` y no toca la clave del sistema.

## Riesgo (nota pedida)

Escribir una preferencia de Windows sin preguntar es **intrusivo**: el instalador
pisa el ajuste de la cuenta aunque el usuario no lo haya pedido en ese momento.
Es una **decisión explícita del usuario**; la válvula de escape es el control de
reversión con confirmación de la app. Además, si el valor era `1` antes de
instalar, el desinstalador lo **elimina** (no lo restaura a `1`): el instalador no
puede conocer el valor previo. Y si se desmarca la tarea `printscreen`, la página
de guía se omite pero el ajuste se escribe igual (es incondicional).

## Pendiente de documentación (no editado por este worker)

- `docs/instalador.md`: sección «Sin sección `[Registry]`», tabla «Qué escribe
  exactamente y qué no», punto «No toca `HKCU\Control Panel\Keyboard`», «Qué no se
  hace», revisión estática («`[Registry]`: ausente»), reversión, I-14 y checklist.
- `packaging/impr-pant-guia.txt` (`InfoAfterFile`): puede seguir diciendo que el
  instalador no cambia el ajuste; hay que revisarlo antes de publicar.

## Cómo se validaría cuando se autorice compilar

1. `ISCC.exe packaging\capturador.iss` → código 0 y artefacto en `packaging\out\`.
2. En cuenta estándar/VM: `reg query "HKCU\Control Panel\Keyboard" /v PrintScreenKeyForSnippingEnabled`
   antes (ausente o valor), instalar, y comprobar `REG_DWORD 0x0`.
3. Desinstalar y comprobar que el valor ya no existe; opcionalmente, que Impr Pant
   vuelve a abrir Recortes.
4. Reinstalar con la app abierta y repetir las pruebas existentes de instancia en
   ejecución. Sin usar el registro real de esta máquina en las pruebas.
