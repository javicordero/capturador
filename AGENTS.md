# AGENTS.md — Capturador

Para las tareas comunes consulta `../mypc-engineering/AGENTS.md` · `../mypc-platform/projects/capturador/`. La compilación debe funcionar sin este repositorio privado.

Reglas de trabajo del repositorio. El plan, la especificación y el estado viven
en `docs/plan.md`, `docs/fase-1.md`, `docs/pruebas.md` y
`docs/swarm-status.md`.

## Validación Linux

Registra cada candidata en la [matriz local](docs/linux-validacion.md#validación-de-la-candidata).

## Commits

- Commits pequeños y frecuentes.
- Uno por funcionalidad o cambio lógico terminado.
- Mensaje claro en inglés.
- Suite en verde antes de commitear.

## Documentación

- La documentación interna del repo se escribe en español.
- La documentación pública (README, notas de release y todo lo que se publique
  en GitHub) se escribe en inglés.

## Lanzamiento

Solo antes de etiquetar o publicar, verifica la candidata con `../mypc-platform/check-release.sh capturador`. Detén el lanzamiento si falla. No edites las copias a mano.
