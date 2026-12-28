# AGENTS.md — Capturador

Para las tareas comunes consulta `../mypc-engineering/AGENTS.md` · `../mypc-platform/projects/capturador/`. La compilación debe funcionar sin este repositorio privado.

Reglas de trabajo del repositorio. El plan, la especificación y el estado viven
en `docs/plan.md`, `docs/fase-1.md`, `docs/pruebas.md` y
`docs/swarm-status.md`.

## Validación Linux

Registra cada candidata en la [matriz local](docs/linux-validacion.md#validación-de-la-candidata).

## Flujo Git y PRs (GitHub Flow)

- `main` está protegida: sin pushes directos, sin force-push y sin rama `dev`
  permanente.
- Todo cambio parte de una rama corta o worktree desde `origin/main`
  (`feat/...`, `fix/...`, `perf/...`, `refactor/...`, `docs/...`, `build/...`)
  y entra por Pull Request hacia `main` (Squash and merge o Rebase and merge;
  evita merges de `main` hacia atrás, usa `git rebase origin/main` si hace
  falta).
- Tras mergear la PR (GitHub borra la rama remota), elimina inmediatamente el
  worktree y la rama local (`git worktree remove`, `git branch -d`,
  `git worktree prune`).
- Releases por PR de release a `main` + tag anotado (`vX.Y.Z` o
  `vX.Y.Z-rc.N`). Hotfixes urgentes con rama puntual `release/X.Y` desde el
  tag afectado solo cuando `main` ya lleve cambios no publicables, con
  cherry-pick de vuelta a `main` y borrado posterior.
- La rama remota `origin/media` aloja vídeos embebidos del README; no es una
  rama de desarrollo ni debe borrarse.

## Commits

- Commits pequeños y frecuentes.
- Uno por funcionalidad o cambio lógico terminado.
- Mensaje claro en inglés.
- Suite en verde antes de commitear.

## Documentación

- La documentación interna del repo se escribe en español.
- La documentación pública (README, notas de release y todo lo que se publique
  en GitHub) se escribe en inglés.

## Actualizador (`rune-updater`)

- `rune_updater::pill!` debe montarse dentro de un contenedor horizontal (`row()`)
  de la barra superior, cabecera, titlebar o tab-strip (antes de `window_controls`
  o de los controles de ventana), nunca en el `col()` raíz donde pueda pisar
  `integrated_titlebar` o empujar el chrome.
- Si ese contenedor está envuelto en `rune::memo(...)`, incluir
  `rune_updater::ready()` y cualquier condición de habilitado/inactividad en la
  clave del memo para que la píldora aparezca automáticamente al terminar la
  descarga.
- Comprobación automática en `vendor/rune-updater/src/lib.rs`: espera inicial
  de 3 s, backoff corto ante fallos (`[5 * 60, 15 * 60, 60 * 60]` s) que se
  reinicia a 6 h al tener éxito, y `Action::Check` inmediato al activar
  `Action::Automatic(true)` si `ready().is_none()`.

## Lanzamiento

Solo antes de etiquetar o publicar, verifica la candidata con `../mypc-platform/check-release.sh capturador`. Detén el lanzamiento si falla. No edites las copias a mano.
