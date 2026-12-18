# AGENTS.md — Capturador

Reglas de trabajo del repositorio. El plan, la especificación y el estado viven
en `docs/plan.md`, `docs/fase-1.md`, `docs/pruebas.md` y
`docs/swarm-status.md`.

## Guías compartidas de Rune

Consulta `../rune-desktop-guidelines/README.md` y
`../rune-desktop-guidelines/AGENTS.md`. Aplica
`../rune-desktop-guidelines/PROMPT.md` según el alcance solicitado.
Mantén la ficha `../rune-desktop-guidelines/paletas/capturador.md`
al cambiar la identidad visual o los datos del repositorio.

Para las versiones Linux, aplica «Compatibilidad y lanzamientos» de
`../rune-desktop-guidelines/arquitectura-linux.md` y registra los resultados
en la [matriz de Capturador](docs/linux-validacion.md#validación-de-la-candidata).
Conserva la comprobación de componentes compartidos en todos los canales.

## Rendimiento para la web

- Sigue `../rune-desktop-guidelines/rendimiento/README.md`. El identificador de
  `../rune-desktop-guidelines/paletas/capturador.md` es `capturador`: registra
  cada serie en `../rune-desktop-guidelines/rendimiento/capturador/<serie>.json`.
- Conserva aquí el código, el método reproducible y las muestras originales.
  Enlaza la serie desde el informe. En el catálogo incluye resultados,
  revisión, fecha, unidad, condiciones y referencia al método. Separa métodos,
  plataformas y unidades incompatibles.
- Usa `"machine": "pavilion-15-v1"` solo si se verificó el portátil de referencia.
  En `environment` indica el sistema, kernel y sesión reales (y sistema de
  archivos si se mide disco), sin repetir hardware. No atribuyas el perfil a
  mediciones históricas de otros equipos.
- Etiquetas y contexto en español e inglés. Registra `samples` en orden de
  ejecución, sin calentamiento ni redondeo adicional. La web calcula la mediana.
  Nunca inventes muestras: si solo queda un agregado histórico, usa `value`
  y especifica el estadístico.
- En el repositorio común, ejecuta `git pull --ff-only` antes de hacer un
  commit separado con las series de Capturador. No edites otras aplicaciones.
  Comunica las series creadas o actualizadas y el commit del catálogo al agente
  web para que sincronice.

## Commits

- Commits pequeños y frecuentes.
- Uno por funcionalidad o cambio lógico terminado.
- Mensaje claro en inglés.
- Suite en verde antes de commitear.

## Documentación

- La documentación interna del repo se escribe en español.
- La documentación pública (README, notas de release y todo lo que se publique
  en GitHub) se escribe en inglés.

## Integración de escritorio en Linux

Antes de crear o cambiar una integración Linux, consulta el catálogo y los candidatos de `../rune-desktop-guidelines/arquitectura-linux.md` y revisa `../desktop-platform/README.md` ([repositorio público](https://github.com/javicordero/desktop-platform)). Reutiliza el contrato existente o la API de Rune antes de duplicar código. Registra necesidades comunes en la guía; extrae solo con dos consumidores del mismo contrato. No exijas acceso privado para compilar.

Solo antes de etiquetar una versión (incluidas las preliminares) o publicarla manualmente, sigue la comprobación de lanzamiento de la guía: actualiza el origen limpio y ejecuta `../desktop-platform/check-release.sh capturador` sobre el commit candidato. Si coincide, sigue con las pruebas de lanzamiento. Solo si la copia está desactualizada y limpia, ejecuta `../desktop-platform/update.sh --apply capturador`, revisa, confirma y repite la comprobación. Si no pasa, deja la versión pendiente. No sincronices por cada push ni edites `vendor/desktop-*` a mano.
