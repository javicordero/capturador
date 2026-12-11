# DOC-AJUSTES · Alinear la guía de Ajustes con el contrato de Impr Pant

**Tarea:** DOC-AJUSTES · **Proyecto:** Capturador
**Archivo asignado:** `docs/ajustes.md` · **Fecha:** 2026-12-11
**Estado:** documento reescrito; sin `cargo`, sin pruebas y sin tocar otros archivos.

## Contexto leído

- `AGENTS.md`.
- `docs/swarm/reports/impr-pant-design.md` completo, incluidas §3 (UX),
  §4 (tomar/liberar), §5 (instalador/desinstalador), §6 (M-06) y
  «Decisiones confirmadas por el usuario».
- `docs/fase-1.md` (sección «Decisión aprobada para el futuro instalador:
  Impr Pant»), `docs/instalador.md` y `docs/swarm-status.md`.

El working tree tenía cambios sin commitear; solo se modificó
`docs/ajustes.md` y se creó este informe. No se ejecutaron comandos de git ni
de compilación.

## Secciones reescritas

1. **Introducción (viñetas iniciales).** Se eliminó «salvo el ajuste de Impr
   Pant que se aplica al arrancar». Ahora dice que todas las opciones se aplican
   por acción explícita, que Impr Pant no se toma al arrancar (el arranque solo
   mantiene o libera lo que Capturador posee) y que la toma requiere aprobación
   (tarea del instalador o botón de Ajustes).
2. **«Dónde se guarda todo».**
   - La fila de Impr Pant mantiene el DWORD
     `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled` pero ya no
     dice «al arrancar se pone en 0»: solo cambia con aprobación.
   - Fila nueva **Respaldo de Impr Pant**: registro de propiedad
     `HKCU\Software\Capturador\PrintScreen` + espejo en `preferences.json`,
     canónico y superviviente al borrado de datos; solo se restaura si el valor
     actual sigue siendo el escrito por Capturador.
   - El párrafo posterior ya no habla de «esos dos valores de usuario»: enumera
     `HKCU\...\Run`, el interruptor de Impr Pant y su respaldo, y aclara que la
     política de equipo se lee pero no se escribe.
3. **«Restablecer valores».** Se añade que conserva el respaldo de Impr Pant y
   que no lo restaura ni lo toma por su cuenta (contrato §2.2 del diseño).
4. **«Estado de los atajos / Atajos en Windows».** Se retira «el panel no habla
   con Windows»: el panel no registra atajos por su cuenta, muestra lo que la
   app obtiene y la tarjeta de Impr Pant sí muestra y cambia el interruptor con
   confirmación y respaldo.
5. **«Impr Pant» (dentro de Captura).** Se sustituye «Ajuste automático al
   arrancar» por el contrato nuevo:
   - tarjeta **Atajo de captura** (combinación, interruptor **Usar Impr Pant**,
     alternativa; por defecto `Ctrl+Alt+C`, reserva `Ctrl+Alt+X` si está
     ocupada; grabar otra combinación apaga el interruptor);
   - tarjeta **Impr Pant en Windows** (estado, entrega, respaldo y acciones
     **Usar Capturador**, **Restaurar ajuste**, **Comprobar entrega** según el
     estado);
   - toma explícita con confirmación; el arranque no toma por su cuenta y sin
     aprobación se usa `Ctrl+Alt+C` (o `Ctrl+Alt+X`);
   - restauración condicional: solo si el actual coincide con el escrito por
     Capturador; si no, aviso y no se toca; al desinstalar, la misma regla sin
     preguntar (decisión confirmada 3);
   - la entrega no se presume: comprobación de 15 s y posible cierre de sesión.
6. **«Impr Pant bloqueado».** `Ctrl+Alt+C` pasa a ser la alternativa por
   defecto y `Ctrl+Alt+X` la reserva ya probada.
7. **«Atajos de teclado».** Se dice «cuatro acciones principales» y se enlaza la
   tarjeta **Atajo de captura** con la sección de Impr Pant.
8. **Tabla de avisos y estados.** Se actualiza la fila de bloqueo
   (`Ctrl+Alt+C`, o `Ctrl+Alt+X` si está ocupada) y se añaden estados nuevos:
   Impr Pant ocupado, entrega sin verificar, valor cambiado por otro, respaldo
   incompleto y cierre de sesión pendiente.

## Restos buscados

Búsqueda en `docs/ajustes.md` de `automático al arrancar`,
`al arrancar se pone`, `Ajustes → General`, `Arreglar Impr Pant`,
`Installer` y `vuelve a aplicar`: **sin coincidencias**. Las menciones
restantes de «al arrancar» son de otras opciones (Inicio con Windows y carpeta
de autoguardado) y se conservan.

## Pendientes y límites

- **Implementación concurrente:** las fases F1–F5 del diseño se están
  implementando en este mismo working tree. Este documento describe el
  contrato, no el estado del código; no se marcó nada como probado.
- **Claves de texto:** las claves `settings.capture.*` y
  `settings.printscreen.*` de §3.3 todavía no existen en
  `src/settings_texts.rs` (solo hay claves antiguas como
  `settings.captures.printscreen`). Por eso la tabla de avisos describe los
  estados sin prometer etiquetas literales; cuando se implementen las claves,
  conviene revisar que los textos coincidan.
- **`Ctrl+Alt+X` como «reserva ya probada»:** procede del diseño (§3.6: ya
  probado libre y alternativa actual), no de una prueba nueva hecha en esta
  tarea.
- **Documentos de otros workers:** `docs/instalador.md` y `docs/fase-1.md`
  ya estaban alineados con el diseño en el working tree; no se tocaron.
  `docs/swarm-status.md` no se editó.
- No se ejecutó `cargo` (no era necesario para un cambio documental).
