# DOC-M01 · Guía de pruebas de Impr Pant alineada con el contrato

**Proyecto:** Capturador · **Fecha:** 2026-12-11
**Archivo asignado:** `docs/pruebas.md` (único archivo de pruebas modificado)
**Contexto leído:** `AGENTS.md`, `docs/swarm/reports/impr-pant-design.md`
(con «Decisiones confirmadas por el usuario»), `docs/fase-1.md`,
`docs/instalador.md`, `docs/swarm-status.md`, `packaging/capturador.iss`
(solo lectura) y el árbol de `src/` (solo lectura).

No se ejecutó la app ni se compiló el instalador. Este informe no marca ninguna
casilla de prueba: la guía sigue siendo manual y todo lo no ejecutado sigue
pendiente.

## Secciones reescritas

| Sección de `docs/pruebas.md` | Cambio |
|---|---|
| Checklist manual, ítem del arranque | Se elimina que «el arranque sí puede cambiar el ajuste»; se documenta arranque sin toma silenciosa, toma explícita en **Ajustes → Atajos de teclado**, entrega física y alternativa `Ctrl+Alt+C`/`Ctrl+Alt+X`. |
| «Impr Pant asignado a Recortes» · párrafo tras la tabla medida | Ya no dice que al arrancar se pone el valor en `0`; remite a la toma explícita y a que registro aceptado ≠ entrega. |
| · Comprobaciones de solo lectura | La viñeta del arranque se sustituye por el contrato: solo se escribe con aprobación explícita; el arranque mantiene/libera lo propio o avisa; reversión solo si `actual == WrittenValue`. |
| · «Estado en este árbol» → «Estado del contrato en este árbol» | Se retiran la banda «Arreglar Impr Pant», `Ajustes → General`, «Usar»/«Revertir» e `impr-pant-*`; se resume el contrato (arranque, toma, entrega, reversión, alternativa, respaldo) y se declara la implementación en curso. |
| · Pasos manuales (1–6) | Se reescriben para el contrato: estado sin toma automática, cancelar/confirmar, comprobar `0` + registro + espejo, entrega con pulsación (15 s), reversión con coincidencia y desajuste sin tocar. |
| · Política de equipo y fallback | La alternativa pasa a `Ctrl+Alt+C` (reserva `Ctrl+Alt+X`), con aviso de AltGr y sin presentar `Ctrl+Alt+X` como única opción. |
| Bloqueos · fila B-1 | Se marca como histórica de la UI anterior; M-01 se ejecuta contra el contrato nuevo y se registra como bloqueado si el build aún no lo implementa. |
| Índice de casos · fila M-01 | «Aplicación automática al arrancar» se sustituye por el contrato completo (toma explícita, entrega, reversión condicionada, alternativa, AltGr, política, «Restablecer valores»). |
| **M-01** | Sección completa reescrita: título, estado, preparación (incluye `reg query` de `HKCU\Software\Capturador\PrintScreen /s` y del espejo `printscreen_written_value`/`printscreen_origin`), 15 pasos, evidencia en `$ev\M-01`, criterio de fallo y «No comprobable aquí». |
| **M-06** · preparación | El registro canónico es `HKCU\Software\Capturador\PrintScreen`; `...\Installer` queda solo como compatibilidad/migración. Se anota que ISCC 6.7.3 está instalado pero compilar sigue pendiente de autorización. |
| **M-06** · evidencia | Se aclara que `installer-antes.txt` solo aplica si hay una clave antigua que migrar. |
| **M-06** · «Nota de coherencia» → «Nota de implementación» | Ya no dice que la implementación esté pendiente: el `.iss` usa el registro unificado y la restauración condicional; lo pendiente es compilar con ISCC y ejecutar la matriz M-06. |

## Afirmaciones obsoletas eliminadas

- «Aplicación automática al arrancar», `StartupGate`, `PS-AUTO-01` y «una vez
  por ejecución» como comportamiento de Impr Pant.
- La banda «Arreglar Impr Pant», «Por qué» y **Ajustes → General** con
  «Usar»/«Revertir» como ubicación del flujo.
- «El instalador actual todavía guarda el respaldo en
  `HKCU\Software\Capturador\Installer`».
- Que la política aprobada de arranque sin toma silenciosa estuviera «pendiente
  de implementación» en el instalador.
- `Ctrl+Alt+X` como única alternativa: ahora `Ctrl+Alt+C` es la propuesta por
  defecto y `Ctrl+Alt+X` la reserva.

## Contrato documentado en M-01

1. Arranque sin toma silenciosa: no escribe `0` por iniciativa propia.
2. Toma explícita desde Ajustes → Atajos de teclado (o tarea del instalador),
   con confirmación.
3. Entrega verificada con pulsación (15 s); registro aceptado no es entrega.
4. Reversión solo si `actual == WrittenValue`; si no, no tocar y avisar.
5. Alternativa `Ctrl+Alt+C`, reserva `Ctrl+Alt+X`.
6. Política de equipo bloqueante: no se modifica ni se pide elevación.
7. AltGr = Ctrl+Alt: aviso si el atajo escribe un carácter.
8. «Restablecer valores» conserva el respaldo de Impr Pant.
9. Registro canónico con espejo en `preferences.json`; el espejo nunca decide
   una restauración.

## Pendientes

- **Ejecutar M-01 en vivo** (nada se ha ejecutado): toma explícita, entrega real
  de la tecla, desajuste, AltGr, política en una VM ya configurada y
  «Restablecer valores».
- **Compilar el instalador con ISCC** (pendiente de autorización del usuario) y
  ejecutar la matriz **M-06** en Windows; M-06a–k no están probados.
- Confirmar en ejecución que el build incluye las fases del diseño; mientras no
  sea así, los pasos correspondientes se registran como **bloqueados**, no
  aprobados.
- `docs/swarm-status.md` no se ha tocado (sigue describiendo `PS-AUTO-01` en la
  tabla de módulos).
