# Publicación y actualización de Capturador

La RC1 no consulta versiones. La primera instalación con actualizador requiere
el paquete nuevo. Los builds locales normales tampoco contactan con GitHub.
El instalador de Windows y el tarball Linux x86_64 del flujo firmado sí
incorporan el canal, en las rutas por usuario predeterminadas. No se actualizan
paquetes de sistema. Solo cambia el ejecutable: si hacen falta recursos o
cambios de instalación, distribuir un instalador completo por separado.

## Preparar el canal estable una vez

Generar una clave Ed25519 propia en un directorio privado, fuera del repositorio,
y conservar copia de recuperación. Con OpenSSL 3 y GitHub CLI:

```sh
umask 077
test ! -e capturador.pem || exit 1
openssl genpkey -algorithm ED25519 -out capturador.pem
public=$(openssl pkey -in capturador.pem -pubout -outform DER | tail -c32 | od -An -v -tx1 | tr -d ' \n')
gh variable set RUNE_UPDATE_KEY --repo javicordero/capturador --body "$public"
gh secret set RUNE_UPDATE_SIGNING_KEY --repo javicordero/capturador --env release < capturador.pem
```

Crear antes el entorno `release` en GitHub con acceso restringido a etiquetas
de publicación. La clave pública va en **Variables del repositorio**, la privada
solo en **Secrets del entorno** de firma. La privada nunca se usa para compilar.
Cambiar la pública impide actualizar los binarios que confían en la anterior;
no rotarla sin una release de transición.

## Cada versión

1. Subir la versión estable en `Cargo.toml`, `Cargo.lock` y `AppVersion` en
   `packaging/capturador.iss`. Probar `cargo test --workspace --locked`.
2. Lanzar manualmente [Signed desktop release](../.github/workflows/release.yml)
   sobre la rama para obtener artefactos de prueba sin publicar. Comprobar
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