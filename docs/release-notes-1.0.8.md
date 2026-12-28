# Capturador 1.0.8

- Improved automatic update detection: the first background check runs after 3 seconds instead of 10, failed checks retry with a shorter backoff (5, 15, and 60 minutes) before resetting to 6 hours on success, and re-enabling automatic updates triggers an immediate check when no update is ready.
- Documented the updater scheduling and `rune_updater::pill!` header placement rules (verified in `panel-header`, ahead of window controls and outside any `rune::memo`).
