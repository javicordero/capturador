# Capturador 0.1.0-rc1 (pre-release)

> **BORRADOR LOCAL.** Estas notas no se han publicado en ninguna release.
> Tag propuesto: `v0.1.0-rc1` · Fecha: 2026-12-11 · Tipo: **pre-release**
> (`gh release create --prerelease`).

Primera entrega preliminar del instalador de Capturador para Windows x64.
Es una **release candidata**: sirve para probar el instalador y la app, no es
una versión estable ni está firmada.

## Descarga

- `Capturador-0.1.0-x64-setup.exe` (11 618 873 bytes)
- `Capturador-0.1.0-x64-setup.exe.sha256`

SHA-256 del instalador publicado:

```text
EF03C2DE0720D9FE161182089731B04E9F78274205DAAC939286962965ECD701
```

## Requisitos

- Windows 10 u 11, 64 bits. El objetivo validado es Windows 11; Windows 10
  todavía no se ha validado.
- En ARM64 se ejecuta con emulación x64 (no hay binario nativo).
- No hace falta administrador: la instalación es por usuario en
  `%LOCALAPPDATA%\Programs\Capturador`.

## Instalación

1. Descarga el `.exe` y el `.sha256` de la misma release.
2. Verifica el checksum (ver abajo).
3. Doble clic en el instalador.
4. Si aparece el aviso de SmartScreen («Windows protegió su PC»), revisa el
   origen y usa «Más información» → «Ejecutar de todas formas» solo si confías
   en la descarga. **No desactives SmartScreen ni el antivirus.**
5. El instalador es por usuario y no pide UAC. La casilla de Impr Pant viene
   marcada por defecto; se puede desmarcar y hay una página que explica qué
   hace antes de instalar.

## Verificar el checksum

```powershell
Get-FileHash .\Capturador-0.1.0-x64-setup.exe -Algorithm SHA256

# Debe coincidir con:
# EF03C2DE0720D9FE161182089731B04E9F78274205DAAC939286962965ECD701
```

También puedes comparar con el contenido del `.sha256`:

```powershell
Get-Content .\Capturador-0.1.0-x64-setup.exe.sha256
```

## Qué incluye

- Cinco modos de captura: región, ventana, monitor bajo el cursor, monitor
  principal y escritorio virtual completo.
- Sesiones de captura y gestión de lote: seleccionar, reordenar, combinar y
  guardar varias capturas.
- Portapapeles multi-imagen: copiar el lote o arrastrar capturas a otras apps.
  El aviso al copiar una captura individual está traducido al idioma activo.
- Galería e historial local, fijar capturas, atajos configurables, temas
  claro/oscuro/sistema, bandeja del sistema e interfaz en español e inglés.
- El idioma elegido en el instalador (English o Spanish) fija el idioma inicial
  de la app; un idioma fijado en Ajustes → Idioma tiene prioridad y el de
  Windows queda como alternativa.
- Ajustes visuales en los avisos de captura: borde de cristal más fino y
  esquinas menos redondeadas.

## Limitaciones conocidas de esta pre-release

- **Instalador sin firmar.** SmartScreen y algunos antivirus pueden avisar.
  Es esperable; no es un fallo del instalador.
- La instalación interactiva y la matriz de pruebas de Impr Pant (M-06) siguen
  pendientes de validación manual. La instalación y desinstalación silenciosas
  sí se verificaron en el equipo de desarrollo.
- La tecla Impr Pant depende del interruptor de Windows, de que otra app no la
  retenga y de que una directiva de equipo no la bloquee.
- Windows 10 y ARM64 no están validados.
- No hay autoactualización ni comprobación de versión.
- Icono genérico: todavía no hay un `.ico` de marca.
- Es una versión preliminar: puede tener fallos.

## Desinstalación y datos

Desinstala desde Configuración → Aplicaciones → Capturador, o desde el acceso
del menú Inicio. No requiere administrador. Los datos de usuario
(`%LOCALAPPDATA%\Capturador`: preferencias, historial y PNG temporales) **no se
borran** al desinstalar.

Si activaste la integración de Impr Pant, el desinstalador restaura el valor
anterior solo si el ajuste actual sigue siendo el que escribió Capturador; si
lo cambiaste tú, no lo toca y avisa.

## Privacidad

Sin cuentas, sin telemetría y sin nube. Capturador funciona offline y no envía
capturas ni texto a ningún servicio.

## Licencia

El proyecto **todavía no declara una licencia**. Las licencias de terceros se
documentan en `packaging/TERCEROS.txt` y `packaging/licenses/`. Esta release se
publica como pre-release de prueba; la licencia debe decidirse antes de una
distribución estable.

## Comentarios

Abre un issue en <https://github.com/javicordero/capturador/issues> indicando
versión de Windows, arquitectura y pasos para reproducir el problema.
