# Capturador

<p align="center"><strong>Captura, acumula y guarda, sin salir del escritorio.</strong></p>

<p align="center">Aplicación de escritorio para Windows: captura una región, una ventana o un monitor, trabaja por lotes y sesiones, y guarda PNG en local.</p>

<p align="center">
  <a href="docs/pruebas.md"><img alt="Plataforma: Windows" src="https://img.shields.io/badge/plataforma-Windows-242424?style=flat-square&labelColor=161616"></a>
  <a href="docs/plan.md"><img alt="Estado: en desarrollo" src="https://img.shields.io/badge/estado-en%20desarrollo-242424?style=flat-square&labelColor=161616"></a>
  <a href="Cargo.toml"><img alt="Versión 0.1.0" src="https://img.shields.io/badge/versi%C3%B3n-0.1.0-242424?style=flat-square&labelColor=161616"></a>
  <a href="Cargo.toml"><img alt="Rust: edition 2024" src="https://img.shields.io/badge/rust-edition%202024-242424?style=flat-square&labelColor=161616"></a>
  <a href="https://github.com/anomalyco/rune"><img alt="Interfaz: Rune" src="https://img.shields.io/badge/interfaz-Rune-242424?style=flat-square&labelColor=161616"></a>
</p>

Capturador es una aplicación local de capturas de pantalla para Windows. La interfaz se dibuja con [Rune](https://github.com/anomalyco/rune) y la integración con el escritorio (captura, portapapeles, registro, bandeja) usa Win32. No hay cuentas, telemetría ni backend de red: las capturas se quedan en tu equipo.

<p align="center"><img src="docs/capturas/real/panel-despues-lote-oscuro.png" alt="Panel de Capturador con un lote de capturas" width="720"></p>

Más capturas de la interfaz, con su contexto y fecha, en [docs/capturas/README.md](docs/capturas/README.md).

## Características

- **Cinco modos de captura** — región libre sobre el escritorio congelado, ventana visible elegida, monitor bajo el puntero, monitor principal y escritorio virtual completo. `Impr Pant` siempre abre el modo región; los demás se eligen de forma explícita en el panel.
- **Lote y sesión** — acumula capturas en orden, selecciónalas, reordénalas y combínalas. En una sesión, cada captura se añade al lote y un indicador flotante muestra el conteo y el botón **Detener**.
- **Portapapeles múltiple** — al copiar un lote se publican todos los PNG como lista de archivos y, a la vez, la última captura como imagen (PNG, DIB y DIBV5); cada destino decide qué formato lee.
- **Guardado sin sobrescribir** — diálogo nativo de archivo o carpeta según el número de elementos, sufijos ante colisiones y autoguardado opcional con plantilla de nombre.
- **Panel, galería e historial** — miniaturas, selección múltiple, copiar rutas, arrastrar archivos reales a Explorer, fijar una captura en su ventana, combinar y un historial local con límites de retención y limpieza conservadora.
- **Ajustes completos** — español e inglés, tema sistema/claro/oscuro, atajos configurables, inicio con Windows, ocultar el panel al perder foco, sonido al capturar y retención del historial.
- **Impr Pant bajo control** — Capturador puede tomar la tecla de Windows con confirmación, guarda un respaldo y solo restaura si el valor sigue siendo el suyo. Si la tecla no está disponible usa `Ctrl+Alt+C` (y `Ctrl+Alt+X` como reserva).
- **Bandeja del sistema** — el panel se oculta y la aplicación sigue residente con sus atajos; solo **Salir** en la bandeja termina el proceso.

## Instalación

Todavía **no hay release publicada ni instalador compilado**: el instalador Inno existe como script en [`packaging/capturador.iss`](packaging/capturador.iss) y no se ha compilado ni probado. Por ahora se compila desde el código.

### Requisitos

- Windows 10/11 de 64 bits. El objetivo validado es Windows 11 de escritorio; Windows 10 aún no se ha validado.
- [Rust](https://rustup.rs/) con el toolchain `x86_64-pc-windows-msvc` y soporte para la edición 2024 del lenguaje.
- Visual Studio Build Tools con la carga de trabajo de C++ y el Windows SDK.
- Git (Rune se consume como dependencia git).

### Desde el código

```powershell
git clone https://github.com/javicordero/capturador.git
cd capturador
cargo run --locked
```

Para el binario optimizado, sin consola auxiliar al abrirlo directamente:

```powershell
cargo build --release --locked
.\target\release\capturador.exe
```

El primer build puede descargar dependencias; el ejecutable no necesita Internet para funcionar.

## Uso

1. Arranca Capturador: aparece el panel y la aplicación queda en la bandeja del sistema.
2. Pulsa `Impr Pant` para seleccionar una región, o usa los botones **Ventana / Monitor / Principal / Escritorio** del panel para los otros modos.
3. Fuera de sesión, `Impr Pant` sustituye el lote al completar la captura; `Ctrl+Impr Pant` la añade. `Ctrl+Impr Pant` inicia además una sesión si no la hay (con su primera captura) y, durante la sesión, captura y añade; `Ctrl+Mayús+Impr Pant` finaliza la sesión conservando el lote.
4. Guarda con `Ctrl+Mayús+S` desde cualquier aplicación o con `Ctrl+S` con el panel enfocado. La galería permite reordenar, fijar, combinar, copiar rutas o arrastrar los archivos.
5. La X del panel (o `Escape`) lo oculta en la bandeja; la aplicación y sus atajos siguen activos. Usa **Salir** en la bandeja para terminar el proceso.

### Impr Pant en Windows

Windows puede retener la tecla para abrir Recortes. El panel avisa cuando ocurre y ofrece **Arreglar Impr Pant**; en **Ajustes → Atajos de teclado**, las tarjetas **Atajo de captura** e **Impr Pant en Windows** muestran el estado, la entrega y el respaldo, y permiten tomar o restaurar el ajuste con confirmación.

Capturador **no toma la tecla al arrancar** ni escribe políticas de equipo: el cambio es siempre explícito y reversible. Tras tomarla, la entrega no se presume: la app pide pulsar la tecla y la comprueba durante 15 s. Si Windows sigue abriendo Recortes, puede hacer falta cerrar sesión y volver a entrar. Recortes no se desinstala ni se deshabilita `Win+Mayús+S`.

## Atajos

| Acción | Atajo por defecto |
| --- | --- |
| Capturar región y sustituir el lote | `Impr Pant` |
| Iniciar sesión o capturar y añadir | `Ctrl+Impr Pant` |
| Finalizar sesión | `Ctrl+Mayús+Impr Pant` |
| Guardar captura o lote (global) | `Ctrl+Mayús+S` |
| Guardar desde el panel (local) | `Ctrl+S` |
| Cancelar el selector | `Escape` |
| Alternativa de captura | `Ctrl+Alt+C` (reserva `Ctrl+Alt+X`) |

Los atajos se configuran en **Ajustes → Atajos de teclado**. `Ctrl+S` está reservado para la ventana y no puede asignarse a un atajo global.

## Privacidad y datos

- **Sin red propia**: no hay cuentas, telemetría ni envío de capturas o texto. La aplicación funciona sin conexión.
- **Todo local**: los ajustes viven en `%LOCALAPPDATA%\Capturador\preferences.json`; el historial y las copias gestionadas, bajo `%LOCALAPPDATA%\Capturador`; las capturas guardadas, en la carpeta que elijas.
- **Portapapeles**: los PNG temporales de pegado se guardan en `%LOCALAPPDATA%\Capturador\Clipboard` y **no se borran automáticamente** al salir. Guarda lo importante fuera de esa carpeta y limpia a mano lo que ya no uses.
- **Registro de Windows**: solo se toca tu cuenta (`HKCU`) y solo con tu acción: inicio con Windows (`...\Run`), el interruptor de Impr Pant y su respaldo en `HKCU\Software\Capturador\PrintScreen`. Las políticas de equipo se leen, nunca se escriben.
- **Sin administrador** para el uso normal.

## Estado y limitaciones

Capturador está en desarrollo activo. La base de Fase 1 (captura, lote, sesión, portapapeles, guardado y panel) está implementada, junto con partes de las fases siguientes (galería, fijar/combinar, historial, ajustes, bandeja y localización ES/EN). **No se considera terminado.**

- Solo Windows; en otros sistemas el binario no ofrece interfaz.
- Release e instalador están bloqueados por decisión del usuario hasta que todo funcione.
- Pendientes de validación manual: entrega física de Impr Pant y matriz del instalador (M-06), AltGr real, política bloqueante en una VM, capturas visuales de las tarjetas de Ajustes, bandeja tras reiniciar Explorer, `Ctrl+S` local frente al global y recuadro → PNG → portapapeles con DPI mixto.
- `cargo test --locked`: 882 pruebas superadas, 0 fallos y 3 sondas opt-in ignoradas.

## Compilar y desarrollar

```powershell
cargo run --locked          # aplicación
cargo test --locked         # suite completa
cargo check --locked --tests
cargo build --release --locked
```

Rune está fijado por revisión (`a32440d3cf78…`). Si se actualiza, hay que mover también todas las entradas `[patch.crates-io]` de `Cargo.toml` a la misma revisión.

Vista headless del panel, sin registrar atajos globales ni capturar pantalla:

```powershell
cargo run --locked -- --snap "$env:TEMP\opencode\capturador-preview.png"
```

También hay escenas aisladas por la variable `CAPTURADOR_SHOT` (`panel`, `settings`, `hud`, `gallery`, `pin`, `toast`, `printscreen`) para desarrollo visual. La arquitectura y los módulos están descritos en [docs/fase-1.md](docs/fase-1.md).

## Documentación

- [Plan de implementación y estado](docs/plan.md)
- [Especificación y arquitectura](docs/fase-1.md)
- [Pruebas y compatibilidad](docs/pruebas.md)
- [Guía de Ajustes](docs/ajustes.md)
- [Instalador](docs/instalador.md)
- [Investigación y decisiones](docs/investigacion.md)
- [Tablero del enjambre](docs/swarm-status.md)
- [Capturas de la interfaz](docs/capturas/README.md)

## Licencia y terceros

El proyecto **todavía no declara una licencia propia**: es una decisión pendiente (ver [docs/instalador.md](docs/instalador.md)). Las licencias de las dependencias y del componente Rune están documentadas en [`packaging/TERCEROS.txt`](packaging/TERCEROS.txt) y [`packaging/licenses/`](packaging/licenses/).
