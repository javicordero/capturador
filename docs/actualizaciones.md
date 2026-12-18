# Publicación y actualización de Capturador

La RC1 no consulta versiones. La primera instalación con actualizador requiere
el paquete nuevo. Los builds locales normales tampoco contactan con GitHub.
El instalador de Windows y el tarball Linux x86_64 del flujo firmado sí
incorporan el canal, en las rutas por usuario predeterminadas. No se actualizan
paquetes de sistema. Solo cambia el ejecutable: si hacen falta recursos o
cambios de instalación, distribuir un instalador completo por separado.

## Firma configurada

El repositorio ya tiene una pareja Ed25519 propia. La variable de repositorio
`RUNE_UPDATE_KEY` contiene la pública en hexadecimal y el secreto de entorno
`RUNE_UPDATE_SIGNING_KEY` contiene la privada en formato PEM. El entorno
`release` solo permite etiquetas `v*.*.*`. La compilación no recibe la privada.
No regenerar claves al publicar: los binarios instalados confían en la original.

Para verificar la firma sin publicar, autorizar temporalmente la rama `main`
en las reglas de despliegue de `release` y lanzar `release.yml` en `main` con
`verify_only=true`. Comprobar que solo se ejecutó `verify`. Retirar la regla
temporal incluso si la verificación falla. La prueba firma un mensaje de uso
único y verifica que la clave pública derivada sea la del repositorio.

## Cada versión

1. Subir la versión estable en `Cargo.toml`, `Cargo.lock` y `AppVersion` en
   `packaging/capturador.iss`. Actualizar la cabecera de `packaging/TERCEROS.txt`
   y redactar las notas públicas en inglés en `docs/release-notes-X.Y.Z.md`. Probar `cargo test --workspace --locked`.
2. Lanzar manualmente [Signed desktop release](../.github/workflows/release.yml)
   sobre la rama con `verify_only=false` para obtener artefactos de prueba sin publicar. Comprobar
   instalación inicial, ajustes, cierre, reinicio y conservación de datos en
   Linux y Windows nativos. No usar la etiqueta de una RC.
3. Una etiqueta `vX.Y.Z` coincidente inicia el mismo flujo: prueba y compila
   en Ubuntu y Windows, genera tarball e instalador, firma cada manifiesto con
   [sign.py](../vendor/rune-updater/sign.py) y publica los dos pares `.bin` /
   `.update`, paquetes y sumas en una release estable. No marcar otra release
   sin esos archivos como `latest`. La firma Ed25519 no es Authenticode.
4. Desde una versión anterior instalada, usar **Ajustes → General → Buscar
   actualizaciones**. Comprobar el aviso, el bloqueo con un lote o una sesión
   en curso, el reinicio sin lote y la instalación opcional al salir. Otra
   comprobación desde el nuevo binario debe indicar «Al día».

## Comportamiento

En builds gestionados se consulta `https://github.com/javicordero/capturador/releases/latest/download/`
tras 10 s y cada seis horas mientras no haya actualización lista. GitHub recibe
una petición de descarga; no se envían capturas, preferencias ni historial.
Desactivar la descarga automática en General evita las comprobaciones periódicas.
El modo manual comprueba y prepara el binario en segundo plano. Los fallos no
bloquean la captura. El reinicio valida la primera ventana y vuelve al binario
previo si no aparece en 20 s. La instalación al salir no relanza ni hace esa prueba.

El directorio `.capturador-updates` junto al ejecutable contiene la descarga,
los bloqueos y la configuración del canal. Al desinstalar manualmente en Linux,
con el proceso cerrado, retirar también ese directorio propio. No borrar el
historial ni las preferencias de captura. Para gestionar sin interfaz:
`capturador --rune-update check|auto|manual|on-quit|no-on-quit`.