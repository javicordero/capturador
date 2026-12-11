# Baseline de consumo (antes del ajuste de flujo)

Fecha: 2026-12-08, proyecto capturador. Fuente: base local de OpenCode (solo lectura),
`opencode stats` y endpoint de uso de OpenCode Go.

## Consumo por agente (sesiones creadas el 2026-12-08)

| Agente | Sesiones | Pasos | Entrada | Salida | Razonamiento | Caché leída | Contexto medio/paso |
|---|---:|---:|---:|---:|---:|---:|---:|
| orchestrator | 4 | 877 | 4.742.864 | 292.434 | 228.991 | 262.832.640 | 299.695 |
| economico-general | 38 | 2.739 | 10.124.115 | 1.116.590 | 1.225.511 | 284.719.679 | 103.950 |
| economico-exploracion | 2 | 109 | 285.790 | 40.983 | 30.454 | 16.036.096 | 147.120 |
| plan | 1 | 52 | 106.948 | 14.215 | 43.420 | 2.814.976 | 54.134 |
| build | 2 | 38 | 82.898 | 6.248 | 9.407 | 1.293.312 | 34.035 |
| null | 1 | 24 | 68.322 | 4.636 | 4.269 | 556.544 | 23.189 |
| **Total** | **48** | **3.839** | **15.410.937** | **1.475.106** | **1.542.052** | **568.253.247** | **148.021** |

## Acciones y compactaciones

- Orquestador: 429 shell, 276 edit, 157 execute, 111 read, 55 subagent, 11 write.
  **873 acciones directas frente a 55 delegaciones.**
- Compactaciones en el día: **0**.
- Workers: 3.048 acciones directas, sin delegación (son hojas del árbol).

## Cuota OpenCode Go (2026-12-08)

- Ventana móvil 5 h: **19%** (reinicio 01:35 local).
- Semanal: **59%** (reinicio lunes 00:00 UTC).
- Mensual: **29%** (reinicio 2027-01-07).
- Allowance de DeepSeek V4.1 Flash en Go: **$100/mes**.
- Precios: entrada $0,15/M, salida $0,60/M, caché leída $0,003/M.
- Recargo **x2** de lunes a viernes 01:00–04:00 y 06:00–10:00 UTC
  (02:00–05:00 y 07:00–11:00 en España).

Estimación a precios de lista para el día: ~$5,8 (568 M de caché = $1,70;
15,4 M de entrada = $2,31; 3,0 M de salida+razonamiento = $1,81), más el
recargo de la franja 2x de la mañana.

## Cómo repetir la comparación

```powershell
opencode stats --project . --days <N> --cost --models --json
```

Y para el desglose por agente y contexto medio:

```sql
with s as (
  select v.*, (select count(*) from session_message m
               where m.session_id = v.id and m.type = 'assistant') steps
  from session_v2 v
  where v.directory like '%capturador%' and v.time_created >= <epoch_ms>
)
select agent, count(*) sessions, sum(steps) steps, sum(tokens_input) tin,
       sum(tokens_output) tout, sum(tokens_reasoning) reas,
       sum(tokens_cache_read) cr,
       round(1.0 * sum(tokens_cache_read) / sum(steps)) avg_ctx
from s group by agent order by cr desc;
```

Criterio de éxito: contexto medio/paso claramente por debajo de 148k, cero
sesiones de orquestación de más de un objetivo, y proporción de delegaciones
muy superior a acciones directas del hub.
