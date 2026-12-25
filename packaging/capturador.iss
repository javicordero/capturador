; Instalador por usuario de Capturador (Inno Setup 6).
;
; Requiere Inno Setup 6.3 o superior por ArchitecturesAllowed=x64compatible.
;
; Compilar desde la raíz del repositorio, después de `cargo build --release --locked`:
;   & "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" packaging\capturador.iss
; Si Inno se instaló para todos los usuarios, usar
; "$env:ProgramFiles(x86)\Inno Setup 6\ISCC.exe".
;
; El resultado queda en packaging\out\ (ver packaging\README.md).
;
; Impr Pant: si la tarea "printscreen" (ver [Tasks]) sigue marcada, el
; instalador desactiva el interruptor de Windows que abre Recortes con Impr
; Pant: escribe PrintScreenKeyForSnippingEnabled=0 en HKCU\Control
; Panel\Keyboard (solo esta cuenta, sin UAC), pero solo si la directiva
; MakePrintScreenKeyYieldable no lo bloquea y el respaldo se pudo crear.
; El respaldo canónico vive en HKCU\Software\Capturador\PrintScreen (Schema,
; Active, WasPresent, PreviousValue, WrittenValue, ChangedAt, Origin y
; LastChange) y sobrevive al borrado de %LOCALAPPDATA%\Capturador. En una
; actualización no se sobrescribe si ya hay un cambio activo. El desinstalador
; restaura el valor previo SOLO si el actual sigue siendo el escrito por
; Capturador; si no coincide, no lo toca y avisa (en silencio lo deja en el
; log). Si la casilla se desmarca no se escribe nada (en una instalación
; silenciosa se aplican las tareas por defecto, salvo /TASKS="!printscreen").
; Migra la antigua clave HKCU\Software\Capturador\Installer. NO desinstala
; Recortes, NO toca Win+Mayús+S, NO crea servicios ni tareas programadas y NO
; pide elevación. Solo limpia archivos propios del actualizador. Al
; desinstalar, y solo si HKCU\...\Run\Capturador apunta exactamente a este
; ejecutable (con o sin --background), borra ese valor de inicio automático
; creado por la app bajo consentimiento.
;
; La tarea "printscreen" está marcada por defecto. Tras instalar, si sigue
; marcada, se ejecuta `capturador.exe --setup-printscreen` (src/main.rs ->
; src/printscreen_setup.rs), que explica el estado, abre Configuración solo si
; el usuario pulsa el botón y pide una comprobación física sin anunciar éxito.

#define AppName "Capturador"
#define AppVersion "1.0.5"
#define AppPublisher "Capturador"
#define AppExeName "capturador.exe"

[Setup]
; AppId estable: no cambiar entre versiones (identifica la instalación y la
; entrada de desinstalación).
AppId={{011FDBB7-79A0-400B-926D-066F11E14811}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={localappdata}\Programs\Capturador
DisableDirPage=yes
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
AllowNoIcons=yes
; Instalación por usuario, sin UAC. Se impide el cambio a "todos los usuarios".
PrivilegesRequired=lowest
; Vacío: no se permite elevar ni cambiar a una instalación compartida.
PrivilegesRequiredOverridesAllowed=
; x64 nativo y ARM64 con emulación x64. Bloquea Windows de 32 bits.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; No usar Restart Manager para cerrar Capturador a la fuerza: si el ejecutable
; está en uso, AppMutex detiene la instalación y se avisa al usuario.
CloseApplications=no
RestartApplications=no
; Nombre del mutex creado por src\platform.rs (CreateMutexW). Si cambia allí,
; hay que cambiarlo aquí; de lo contrario no se detecta la instancia abierta.
AppMutex=Local\Capturador.Phase1.9d018c
; No recordar la selección de tareas de instalaciones anteriores: cada
; instalación muestra la casilla de Impr Pant marcada por defecto y no se
; reaplica nada a espaldas del usuario.
UsePreviousTasks=no
UsePreviousAppDir=yes
ChangesAssociations=no
ChangesEnvironment=no
OutputDir=out
OutputBaseFilename=Capturador-{#AppVersion}-x64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Selector de idioma antes que cualquier otra página. English va primero en
; [Languages] y LanguageDetectionMethod=none impide que Inno preseleccione el
; idioma de Windows (en un Windows en español, uilanguage elegiría Spanish).
; UsePreviousLanguage=no evita que una ejecución anterior cambie la preselección.
ShowLanguageDialog=yes
LanguageDetectionMethod=none
UsePreviousLanguage=no
UninstallDisplayName={#AppName} {#AppVersion} (x64)
; Icono de marca del instalador y del desinstalador. La ruta es relativa a
; SourceDir (la carpeta de este .iss); el .ico lo genera
; packaging\icons\build-icons.py desde el PNG oficial. Los accesos usan el
; icono embebido en el ejecutable.
SetupIconFile=windows\capturador.ico
UninstallDisplayIcon={app}\{#AppExeName}
VersionInfoVersion={#AppVersion}.0
VersionInfoProductVersion={#AppVersion}.0
VersionInfoCompany={#AppPublisher}
VersionInfoDescription={#AppName} Setup
VersionInfoProductName={#AppName}
; Firma Authenticode opcional, pendiente de certificado y de configurar un
; SignTool llamado "signtool". No activar hasta probarlo (ver README):
;SignTool=signtool
;SignedUninstaller=yes

[Languages]
; English primero: con LanguageDetectionMethod=none, Inno preselecciona el
; primer idioma de la lista (ver [Setup]), aunque Windows esté en español.
; Spanish sigue disponible en el selector. /LANG=english|spanish fuerza el
; idioma en instalaciones silenciosas.
; InfoAfterFile se elige por idioma: la guía final también está traducida.
Name: "english"; MessagesFile: "compiler:Default.isl"; InfoAfterFile: "impr-pant-guia-en.txt"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"; InfoAfterFile: "impr-pant-guia.txt"

[Tasks]
; Marcada por defecto SOLO aquí, en el instalador (Inno marca por defecto las
; tareas sin "unchecked"). UsePreviousTasks=no evita que una instalación
; anterior la recuerde desmarcada. La app no toma Impr Pant por su cuenta al
; arrancar: solo mantiene o libera un cambio que ya sea suyo; la toma es esta
; tarea o una acción explícita en Ajustes.
Name: "printscreen"; Description: "{cm:PrintScreenTask}"; GroupDescription: "{cm:WindowsIntegration}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "TERCEROS.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "impr-pant-guia.txt"; DestDir: "{app}"; DestName: "Guia-ImprPant.txt"; Flags: ignoreversion; Check: IsSpanishLanguage
Source: "impr-pant-guia-en.txt"; DestDir: "{app}"; DestName: "PrintScreen-Guide.txt"; Flags: ignoreversion; Check: IsEnglishLanguage

[UninstallDelete]
Type: files; Name: "{app}\.capturador-updates\apply.exe"
Type: files; Name: "{app}\.capturador-updates\booted"
Type: files; Name: "{app}\.capturador-updates\download"
Type: files; Name: "{app}\.capturador-updates\error"
Type: files; Name: "{app}\.capturador-updates\host.tmp"
Type: files; Name: "{app}\.capturador-updates\instances"
Type: files; Name: "{app}\.capturador-updates\manifest"
Type: files; Name: "{app}\.capturador-updates\manifest.tmp"
Type: files; Name: "{app}\.capturador-updates\manual"
Type: files; Name: "{app}\.capturador-updates\next"
Type: files; Name: "{app}\.capturador-updates\on-quit"
Type: files; Name: "{app}\.capturador-updates\payload"
Type: files; Name: "{app}\.capturador-updates\previous"
Type: files; Name: "{app}\.capturador-updates\worker"
Type: dirifempty; Name: "{app}\.capturador-updates"

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Comment: "{#AppName}"
; IconFilename: el ejecutable lleva el icono de marca; el .txt por defecto
; mostraría el icono del editor de texto.
Name: "{group}\{cm:PrintScreenGuideShortcut}"; Filename: "{app}\Guia-ImprPant.txt"; IconFilename: "{app}\{#AppExeName}"; Check: IsSpanishLanguage
Name: "{group}\{cm:PrintScreenGuideShortcut}"; Filename: "{app}\PrintScreen-Guide.txt"; IconFilename: "{app}\{#AppExeName}"; Check: IsEnglishLanguage
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Run]
; El flag está implementado en src/main.rs (se atiende antes de crear ninguna
; ventana) y en src/printscreen_setup.rs. Solo se ofrece si la tarea
; printscreen sigue marcada; skipifsilent evita cualquier automatización en
; /SILENT. No escribe el ajuste de Windows ni anuncia éxito.
Filename: "{app}\{#AppExeName}"; Parameters: "--setup-printscreen"; WorkingDir: "{app}"; Description: "{cm:RunPrintScreenSetup}"; Tasks: printscreen; Flags: postinstall nowait skipifsilent
; Opcional y desmarcado. Capturador solo intercepta Impr Pant mientras el
; proceso está abierto; tras la guía hay que abrirlo para la prueba física.
Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"; Description: "{cm:RunOpenApp}"; Flags: postinstall nowait skipifsilent unchecked

[CustomMessages]
; Textos propios del instalador en ambos idiomas. English es el idioma por
; defecto; Spanish se elige en el selector. No debe haber fugas: en modo
; inglés no se muestra español y viceversa. %n es un salto de línea.
; Página de tareas y accesos.
english.WindowsIntegration=Windows integration:
spanish.WindowsIntegration=Integración con Windows:
english.PrintScreenTask=Use Capturador as the default app for Print Screen (Capturador must be open)
spanish.PrintScreenTask=Usar Capturador como aplicación predeterminada para Impr Pant (Capturador debe estar abierto)
english.PrintScreenGuideShortcut=Print Screen guide
spanish.PrintScreenGuideShortcut=Guía de Impr Pant
english.RunPrintScreenSetup=Continue with Print Screen setup (Capturador guide)
spanish.RunPrintScreenSetup=Continuar con la configuración de Impr Pant (guía de Capturador)
english.RunOpenApp=Open Capturador to check Print Screen
spanish.RunOpenApp=Abrir Capturador para comprobar Impr Pant
; Página de consentimiento de Impr Pant.
english.PrintScreenPageTitle=Print Screen with Capturador
spanish.PrintScreenPageTitle=Impr Pant con Capturador
english.PrintScreenPageSubtitle=Review this explanation before continuing. With the box checked, the installer will turn off the Windows switch that opens Snipping Tool with Print Screen for your account.
spanish.PrintScreenPageSubtitle=Revisa esta explicación antes de continuar. Con la casilla marcada, el instalador desactivará el interruptor de Recortes para tu cuenta.
english.PrintScreenGuideWhat=What this option does%nCapturador registers Print Screen for this Windows account only while the process is open. If you leave the Print Screen box checked, this installer turns off, for your account, the Windows switch that opens Snipping Tool with Print Screen (HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled = 0) only if the machine policy allows it. Before that it saves your current value in HKCU\Software\Capturador\PrintScreen; that backup survives deleting the app data and is not overwritten on an upgrade. On uninstall that value is restored (or removed if it did not exist) only if the current setting is still the one Capturador wrote; if you changed it yourself, it is left alone and you are warned. Capturador startup never turns Print Screen off on its own. If you uncheck the box, nothing is written. You can also change it by hand in Settings → Accessibility → Keyboard.%n%nWhen the installation finishes, you will be offered to open the Capturador guide (checked by default). That guide opens Settings only if you press “Open Accessibility” and then asks you to check the key; it does not announce success.
spanish.PrintScreenGuideWhat=Qué hace esta opción%nCapturador registra Impr Pant para esta cuenta de Windows solo mientras el proceso está abierto. Si dejas marcada la casilla de Impr Pant, este instalador desactiva para tu cuenta el interruptor de Windows que abre Recortes con Impr Pant (HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled = 0) solo si la directiva del equipo lo permite. Antes guarda el valor que tuvieras en HKCU\Software\Capturador\PrintScreen; ese respaldo no se borra al eliminar los datos de la aplicación y no se sobrescribe en una actualización. Al desinstalar se restaura ese valor (o se elimina si no existía) solo si el ajuste actual sigue siendo el que escribió Capturador; si lo cambiaste tú, no se toca y se avisa. El arranque de Capturador no vuelve a desactivar Impr Pant por su cuenta. Si desmarcas la casilla, no se escribe nada. También puedes cambiarlo a mano en Configuración → Accesibilidad → Teclado.%n%nAl terminar, se ofrecerá abrir la guía de Capturador (marcada por defecto). Esa guía abre Configuración solo si pulsas «Abrir Accesibilidad» y después te pide comprobar la tecla; no anuncia éxito.
english.PrintScreenGuideCheck=How to check it (the installer cannot confirm it)%n1. Finish the installation and follow the Capturador guide.%n2. Open Capturador and leave it open.%n3. Open another application and press Print Screen.%n4. The Capturador picker should appear. If Snipping Tool appears instead, the Windows switch is still on, a machine policy blocks the key, or another application is using it.%n5. Check in the Capturador panel whether the shortcut registration is accepted; if it failed, use Retry in Settings → Keyboard shortcuts.
spanish.PrintScreenGuideCheck=Cómo comprobarlo (el instalador no puede confirmarlo)%n1. Termina la instalación y sigue la guía de Capturador.%n2. Abre Capturador y déjalo abierto.%n3. Abre otra aplicación y pulsa Impr Pant.%n4. Debe aparecer el selector de Capturador. Si aparece Recortes, el interruptor de Windows sigue activo, una directiva del equipo bloquea la tecla o hay otra aplicación usándola.%n5. Revisa en el panel de Capturador si el registro del atajo aparece aceptado; si falló, usa Reintentar en Ajustes → Atajos de teclado.
english.PrintScreenGuideRevert=How to revert it%nClose Capturador and turn “Use Print Screen to open screen capture” back on in Settings → Accessibility → Keyboard. Capturador will not turn it off again without your approval. Uninstalling Capturador restores the previous value (or removes it if it did not exist) only if the current one is still the one Capturador wrote; if it does not match, it warns and leaves it alone. Snipping Tool is not uninstalled and Win+Shift+S is not modified.
spanish.PrintScreenGuideRevert=Cómo revertirlo%nCierra Capturador y vuelve a activar «Usar Impr Pant para abrir la captura de pantalla» en Configuración → Accesibilidad → Teclado. Capturador no volverá a desactivarlo sin tu aprobación. Desinstalar Capturador restaura el valor anterior (o lo elimina si no existía) solo si el actual sigue siendo el escrito por Capturador; si no coincide, avisa y no lo toca. No se desinstala Recortes ni se modifica Win+Mayús+S.
english.PrintScreenGuideFinal=If you do not want to touch Windows settings, go back to the previous page and uncheck the box.
spanish.PrintScreenGuideFinal=Si no quieres tocar la configuración de Windows, vuelve a la página anterior y desmarca la casilla.
; Avisos de [Code].
english.MsgNoActiveValue=The backup record has no readable Active value; nothing is restored.
spanish.MsgNoActiveValue=El registro de respaldo no tiene un Active legible; no se restaura nada.
english.MsgNoWasPresent=The backup record has no WasPresent value; nothing is restored.
spanish.MsgNoWasPresent=El registro de respaldo no tiene WasPresent; no se restaura nada.
english.MsgIncompleteBackup=The backup is incomplete (WasPresent=1 without PreviousValue); nothing is restored.
spanish.MsgIncompleteBackup=El respaldo está incompleto (WasPresent=1 sin PreviousValue); no se restaura nada.
english.MsgIncompleteLegacyBackup=The old backup is incomplete (WasPresent=1 without PreviousValue); nothing is restored.
spanish.MsgIncompleteLegacyBackup=El respaldo antiguo está incompleto (WasPresent=1 sin PreviousValue); no se restaura nada.
english.MsgCannotReadCurrent=Could not read the current Print Screen setting; nothing has been changed.
spanish.MsgCannotReadCurrent=No se pudo leer el ajuste actual de Impr Pant; no se ha cambiado nada.
english.MsgRestoreFailed=Could not restore the previous Print Screen setting; the backup is kept. You can change it by hand in Settings → Accessibility → Keyboard.
spanish.MsgRestoreFailed=No se pudo restaurar el ajuste anterior de Impr Pant; el respaldo se conserva. Puedes cambiarlo a mano en Configuración → Accesibilidad → Teclado.
english.MsgRestoreUnverified=Could not verify the restored Print Screen setting; the backup is kept. Check Settings → Accessibility → Keyboard.
spanish.MsgRestoreUnverified=No se pudo verificar la restauración del ajuste de Impr Pant; el respaldo se conserva. Revisa Configuración → Accesibilidad → Teclado.
english.MsgRestoreUnexpected=The Print Screen setting did not end up as expected; the backup is kept. Check Settings → Accessibility → Keyboard.
spanish.MsgRestoreUnexpected=El ajuste de Impr Pant no quedó como se esperaba; el respaldo se conserva. Revisa Configuración → Accesibilidad → Teclado.
english.MsgCurrentNotOurs=The current Print Screen setting is not the one Capturador wrote, so it has not been restored. You can change it in Settings → Accessibility → Keyboard.
spanish.MsgCurrentNotOurs=El ajuste actual de Impr Pant no es el que escribió Capturador, así que no se ha restaurado. Puedes cambiarlo en Configuración → Accesibilidad → Teclado.
english.MsgPolicyBlocked=The machine policy “Make the Print Screen key yieldable” is disabled (MakePrintScreenKeyYieldable = 0), so your account's Print Screen setting has not been changed: Windows would still keep the key. Ask whoever administers the machine to review that policy or choose another shortcut in Capturador.
spanish.MsgPolicyBlocked=La directiva de equipo «Hacer que la tecla Imprimir pantalla sea reasignable» está deshabilitada (MakePrintScreenKeyYieldable = 0), así que no se ha cambiado el ajuste de Impr Pant de tu cuenta: Windows seguiría reteniendo la tecla. Pide a quien administra el equipo que revise esa directiva o elige otro atajo en Capturador.
english.MsgWriteFailed=Could not write the Print Screen setting. Check HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled or change it by hand in Settings → Accessibility → Keyboard.
spanish.MsgWriteFailed=No se pudo escribir el ajuste de Impr Pant. Revisa HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled o cámbialo a mano en Configuración → Accesibilidad → Teclado.
english.MsgChangedAfterWrite=The Print Screen setting changed right after it was written, so Capturador will not claim it or restore it on uninstall. Check Settings → Accessibility → Keyboard.
spanish.MsgChangedAfterWrite=El ajuste de Impr Pant cambió justo después de escribirlo, así que Capturador no lo dará por suyo ni lo restaurará al desinstalar. Revisa Configuración → Accesibilidad → Teclado.
english.MsgNotConfirmed=Could not confirm that the Print Screen switch stayed off. Check HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled or turn it off by hand in Settings → Accessibility → Keyboard.
spanish.MsgNotConfirmed=No se pudo confirmar que el interruptor de Impr Pant quedara desactivado. Revisa HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled o desactívalo a mano en Configuración → Accesibilidad → Teclado.
; Diagnóstico del log (el log de Inno es en inglés; aquí también se traduce).
english.LogPrefix=Print Screen:
spanish.LogPrefix=Impr Pant:
english.LogRecordExists=a new record already exists; the old key is not migrated
spanish.LogRecordExists=ya existe el registro nuevo; no se migra la clave antigua
english.LogLegacyIncoherent=old key is inconsistent (WasPresent=1 without PreviousValue); not migrated
spanish.LogLegacyIncoherent=clave antigua incoherente (WasPresent=1 sin PreviousValue); no se migra
english.LogLegacyMigrated=old backup migrated as Origin=legacy-installer
spanish.LogLegacyMigrated=respaldo antiguo migrado como Origin=legacy-installer
english.LogMigrationFailed=migration failed; the old key is kept
spanish.LogMigrationFailed=falló la migración; se conserva la clave antigua
english.LogTaskUnchecked=task unchecked; the registry is not touched
spanish.LogTaskUnchecked=tarea desmarcada; no se toca el registro
english.LogPolicyBlocked=machine policy blocks it; the user value is not written
spanish.LogPolicyBlocked=directiva de equipo bloqueante; no se escribe el valor de usuario
english.LogAlreadyOwned=an active backup already exists; the value is not overwritten or rewritten
spanish.LogAlreadyOwned=ya hay un respaldo activo; no se sobrescribe ni se reescribe el valor
english.LogReadFailed=could not read the current value; nothing is written
spanish.LogReadFailed=no se pudo leer el valor actual; no se escribe
english.LogAlreadyZero=the value was already 0; no backup is created and nothing is written
spanish.LogAlreadyZero=el valor ya era 0; no se crea respaldo ni se escribe
english.LogBackupWriteFailed=could not write the backup; the user value is not written
spanish.LogBackupWriteFailed=no se pudo escribir el respaldo; no se escribe el valor de usuario
english.LogValueWriteFailed=writing PrintScreenKeyForSnippingEnabled failed; the backup is discarded
spanish.LogValueWriteFailed=falló la escritura de PrintScreenKeyForSnippingEnabled; se descarta el respaldo
english.LogApplied=PrintScreenKeyForSnippingEnabled = 0 written and confirmed
spanish.LogApplied=PrintScreenKeyForSnippingEnabled = 0 escrito y confirmado
english.LogRereadFailed=could not re-read the value after writing it; the backup is kept
spanish.LogRereadFailed=no se pudo releer el valor tras escribirlo; se conserva el respaldo
english.LogMismatch=the re-read did not return 0; the backup is marked inactive
spanish.LogMismatch=la relectura no devolvió 0; el respaldo se marca inactivo
english.LogBackupInactive=the backup record is inactive; nothing is restored
spanish.LogBackupInactive=el registro de respaldo está inactivo; no se restaura nada
english.LogNoBackup=there is no backup; nothing is restored
spanish.LogNoBackup=no hay respaldo; no se restaura nada
english.LogAlreadyRestored=the value was already restored; the backup is cleared without writing
spanish.LogAlreadyRestored=el valor ya estaba restaurado; se limpia el respaldo sin escribir
english.LogRestoreWriteFailed=restoring the previous value failed; the backup is kept
spanish.LogRestoreWriteFailed=falló la restauración del valor previo; se conserva el respaldo
english.LogRestoreRereadFailed=could not re-read the restored value; the backup is kept
spanish.LogRestoreRereadFailed=no se pudo releer el valor restaurado; se conserva el respaldo
english.LogRestored=previous value restored and verified; backup cleared
spanish.LogRestored=valor previo restaurado y verificado; respaldo limpiado
english.LogRestoreUnconfirmed=the re-read does not confirm the restore; the backup is kept
spanish.LogRestoreUnconfirmed=la relectura no confirma la restauración; se conserva el respaldo
english.LogValueMismatch=the current value is not the one Capturador wrote; it is not touched
spanish.LogValueMismatch=el valor actual no es el escrito por Capturador; no se toca
english.LogPolicyZero=MakePrintScreenKeyYieldable = 0; the user value was not written
spanish.LogPolicyZero=directiva MakePrintScreenKeyYieldable = 0; no se escribió el valor de usuario
english.LogHadBackup=there was an active backup; the user value was not rewritten
spanish.LogHadBackup=había un respaldo activo; no se ha reescrito el valor de usuario
english.LogNothingToChange=the value was already 0; there was nothing to change
spanish.LogNothingToChange=el valor ya era 0; no había nada que cambiar
english.LogConfirmed=PrintScreenKeyForSnippingEnabled = 0 confirmed after installation
spanish.LogConfirmed=PrintScreenKeyForSnippingEnabled = 0 confirmado tras la instalación
english.LogNotConfirmed=could not confirm PrintScreenKeyForSnippingEnabled = 0
spanish.LogNotConfirmed=no se pudo confirmar PrintScreenKeyForSnippingEnabled = 0

[Code]
const
  PrintScreenKeyName = 'PrintScreenKeyForSnippingEnabled';
  PrintScreenKeySubKey = 'Control Panel\Keyboard';
  PrintScreenRecordSubKey = 'Software\Capturador\PrintScreen';
  PrintScreenLegacySubKey = 'Software\Capturador\Installer';
  AppLanguageSubKey = 'Software\Capturador\Language';
  AppLanguageValueName = 'Installer';
  ExplorerPolicySubKey = 'SOFTWARE\Policies\Microsoft\Windows\Explorer';
  PrintScreenPolicyName = 'MakePrintScreenKeyYieldable';

var
  PrintScreenPage: TOutputMsgWizardPage;
  // Resultado del intento de instalación: 'skipped', 'blocked', 'owned',
  // 'already-zero', 'applied', 'unverified', 'mismatch' o 'failed'.
  PrintScreenOutcome: String;

// Texto propio en el idioma activo. %n se convierte en salto de línea por si
// CustomMessage no lo expande ya.
function MsgText(const MsgName: String): String;
begin
  Result := CustomMessage(MsgName);
  StringChangeEx(Result, '%n', #13#10, True);
end;

function IsLanguage(const LanguageName: String): Boolean;
begin
  Result := CompareText(ExpandConstant('{language}'), LanguageName) = 0;
end;

function IsEnglishLanguage: Boolean;
begin
  Result := IsLanguage('english');
end;

function IsSpanishLanguage: Boolean;
begin
  Result := IsLanguage('spanish');
end;

procedure LogMessage(const Text: String);
begin
  Log(CustomMessage('LogPrefix') + ' ' + Text);
end;

procedure LogPS(const MsgName: String);
begin
  LogMessage(CustomMessage(MsgName));
end;

function IsLeapYearValue(Year: Integer): Boolean;
begin
  Result := ((Year mod 4 = 0) and (Year mod 100 <> 0)) or (Year mod 400 = 0);
end;

function DaysInMonthValue(Year, Month: Integer): Integer;
begin
  case Month of
    2:
      if IsLeapYearValue(Year) then
        Result := 29
      else
        Result := 28;
    4, 6, 9, 11:
      Result := 30;
  else
    Result := 31;
  end;
end;

// ChangedAt es diagnóstico: segundos desde 1970 en UTC, no en hora local. El
// reloj de esta versión de Inno es local, así que se suma el sesgo vigente de
// Windows (UTC = local + sesgo, en minutos). Un DWORD alcanza hasta 2106, como
// documenta el diseño.
function UnixNow: Cardinal;
var
  Stamp: String;
  Y, M, D, H, Mi, S: Integer;
  Days: Int64;
  I: Integer;
  Bias: Cardinal;
begin
  // Este Inno (6.7.3) no expone Now/DecodeDate/TDateTime: se pide la fecha y
  // hora local ya formateada y se parsea.
  Stamp := GetDateTimeString('yyyy/mm/dd hh:nn:ss', '/', ':');
  Y := StrToIntDef(Copy(Stamp, 1, 4), 0);
  M := StrToIntDef(Copy(Stamp, 6, 2), 0);
  D := StrToIntDef(Copy(Stamp, 9, 2), 0);
  H := StrToIntDef(Copy(Stamp, 12, 2), 0);
  Mi := StrToIntDef(Copy(Stamp, 15, 2), 0);
  S := StrToIntDef(Copy(Stamp, 18, 2), 0);
  Days := 0;
  for I := 1970 to Y - 1 do
    if IsLeapYearValue(I) then
      Days := Days + 366
    else
      Days := Days + 365;
  for I := 1 to M - 1 do
    Days := Days + DaysInMonthValue(Y, I);
  Days := Days + D - 1;
  Result := Cardinal(Days * 86400 + H * 3600 + Mi * 60 + S);
  // ActiveTimeBias ya incluye el horario de verano; Bias es la reserva. Un
  // sesgo negativo (p. ej. UTC+2 = -120) se suma módulo 2^32 y da igual.
  if RegQueryDWordValue(HKLM, 'SYSTEM\CurrentControlSet\Control\TimeZoneInformation', 'ActiveTimeBias', Bias) then
    Result := Result + Bias * 60
  else if RegQueryDWordValue(HKLM, 'SYSTEM\CurrentControlSet\Control\TimeZoneInformation', 'Bias', Bias) then
    Result := Result + Bias * 60;
end;

// True si se pudo leer; Exists distingue «no existe» de un error de lectura.
function ReadPrintScreenValue(var Value: Cardinal; var Exists: Boolean): Boolean;
begin
  Exists := RegValueExists(HKCU, PrintScreenKeySubKey, PrintScreenKeyName);
  if Exists then
    Result := RegQueryDWordValue(HKCU, PrintScreenKeySubKey, PrintScreenKeyName, Value)
  else
  begin
    Value := 0;
    Result := True;
  end;
end;

function PolicyBlocksPrintScreen: Boolean;
var
  PolicyValue: Cardinal;
begin
  Result := RegQueryDWordValue(HKLM, ExplorerPolicySubKey, PrintScreenPolicyName, PolicyValue) and (PolicyValue = 0);
end;

function PrintScreenRecordIsActive: Boolean;
var
  Active: Cardinal;
begin
  Result := RegQueryDWordValue(HKCU, PrintScreenRecordSubKey, 'Active', Active) and (Active <> 0);
end;

function RegistryKeyIsEmpty(RootKey: Integer; const SubKey: String): Boolean;
var
  ValueNames: TArrayOfString;
  SubKeyNames: TArrayOfString;
begin
  Result := False;
  if not RegGetValueNames(RootKey, SubKey, ValueNames) then
    Exit;
  if not RegGetSubkeyNames(RootKey, SubKey, SubKeyNames) then
    Exit;
  Result := (GetArrayLength(ValueNames) = 0) and (GetArrayLength(SubKeyNames) = 0);
end;

// Código de idioma que se deja a la app: 'en'/'es' por prefijo del idioma
// activo del instalador, o '' si no se reconoce.
function InstallerLanguageCode: String;
var
  Active: String;
begin
  Active := ExpandConstant('{language}');
  if CompareText(Copy(Active, 1, 7), 'english') = 0 then
    Result := 'en'
  else if CompareText(Copy(Active, 1, 7), 'spanish') = 0 then
    Result := 'es'
  else
    Result := '';
end;

// Deja el idioma inicial de la app en HKCU\Software\Capturador\Language.
// Solo es un valor por defecto: un language explícito en preferences.json
// tiene prioridad y el desinstalador borra este marcador. Un idioma no
// reconocido no escribe nada.
procedure RecordInstallerLanguage;
var
  Code: String;
begin
  Code := InstallerLanguageCode;
  if Code = '' then
  begin
    Log('Language: unrecognised installer language; no marker written');
    Exit;
  end;
  if RegWriteStringValue(HKCU, AppLanguageSubKey, AppLanguageValueName, Code) then
    Log('Language: app language marker = ' + Code)
  else
    Log('Language: could not write the app language marker');
end;

// Borra solo el marcador propio; nunca toca PrintScreen ni la clave legacy.
procedure ClearInstallerLanguage;
begin
  RegDeleteValue(HKCU, AppLanguageSubKey, AppLanguageValueName);
  RegDeleteKeyIfEmpty(HKCU, AppLanguageSubKey);
end;

procedure ClearPrintScreenRecord;
begin
  RegDeleteValue(HKCU, PrintScreenRecordSubKey, 'Schema');
  RegDeleteValue(HKCU, PrintScreenRecordSubKey, 'Active');
  RegDeleteValue(HKCU, PrintScreenRecordSubKey, 'WasPresent');
  RegDeleteValue(HKCU, PrintScreenRecordSubKey, 'PreviousValue');
  RegDeleteValue(HKCU, PrintScreenRecordSubKey, 'WrittenValue');
  RegDeleteValue(HKCU, PrintScreenRecordSubKey, 'ChangedAt');
  RegDeleteValue(HKCU, PrintScreenRecordSubKey, 'Origin');
  RegDeleteValue(HKCU, PrintScreenRecordSubKey, 'LastChange');
  if RegistryKeyIsEmpty(HKCU, PrintScreenRecordSubKey) then
    RegDeleteKeyIfEmpty(HKCU, PrintScreenRecordSubKey);
end;

procedure ClearLegacyPrintScreenRecord;
begin
  RegDeleteValue(HKCU, PrintScreenLegacySubKey, 'PreviousValue');
  RegDeleteValue(HKCU, PrintScreenLegacySubKey, 'WasPresent');
  if RegistryKeyIsEmpty(HKCU, PrintScreenLegacySubKey) then
    RegDeleteKeyIfEmpty(HKCU, PrintScreenLegacySubKey);
end;

function WritePrintScreenRecord(WasPresentValue, PreviousValue: Cardinal; const Origin: String): Boolean;
var
  Ok: Boolean;
begin
  Ok := True;
  if not RegWriteDWordValue(HKCU, PrintScreenRecordSubKey, 'Schema', 1) then Ok := False;
  if not RegWriteDWordValue(HKCU, PrintScreenRecordSubKey, 'Active', 1) then Ok := False;
  if not RegWriteDWordValue(HKCU, PrintScreenRecordSubKey, 'WasPresent', WasPresentValue) then Ok := False;
  if WasPresentValue <> 0 then
  begin
    if not RegWriteDWordValue(HKCU, PrintScreenRecordSubKey, 'PreviousValue', PreviousValue) then Ok := False;
  end
  else
    RegDeleteValue(HKCU, PrintScreenRecordSubKey, 'PreviousValue');
  if not RegWriteDWordValue(HKCU, PrintScreenRecordSubKey, 'WrittenValue', 0) then Ok := False;
  if not RegWriteDWordValue(HKCU, PrintScreenRecordSubKey, 'ChangedAt', UnixNow) then Ok := False;
  if not RegWriteStringValue(HKCU, PrintScreenRecordSubKey, 'Origin', Origin) then Ok := False;
  if not RegWriteStringValue(HKCU, PrintScreenRecordSubKey, 'LastChange', 'applied') then Ok := False;
  Result := Ok;
end;

// Migra el respaldo de la clave antigua del instalador. Solo se llama con la
// tarea marcada: con la tarea desmarcada no se crea ningún registro.
procedure MigrateLegacyPrintScreenRecord;
var
  WasPresentValue: Cardinal;
  PreviousValue: Cardinal;
begin
  if RegValueExists(HKCU, PrintScreenRecordSubKey, 'Schema') or
     RegValueExists(HKCU, PrintScreenRecordSubKey, 'Active') or
     RegValueExists(HKCU, PrintScreenRecordSubKey, 'WasPresent') then
  begin
    LogPS('LogRecordExists');
    Exit;
  end;
  if not RegQueryDWordValue(HKCU, PrintScreenLegacySubKey, 'WasPresent', WasPresentValue) then
    Exit;
  PreviousValue := 0;
  if WasPresentValue <> 0 then
  begin
    if not RegQueryDWordValue(HKCU, PrintScreenLegacySubKey, 'PreviousValue', PreviousValue) then
    begin
      LogPS('LogLegacyIncoherent');
      Exit;
    end;
  end;
  if WritePrintScreenRecord(WasPresentValue, PreviousValue, 'legacy-installer') then
  begin
    ClearLegacyPrintScreenRecord;
    LogPS('LogLegacyMigrated');
  end
  else
  begin
    ClearPrintScreenRecord;
    LogPS('LogMigrationFailed');
  end;
end;

function PrintScreenTaskSelected: Boolean;
begin
  Result := WizardIsTaskSelected('printscreen');
end;

function PrintScreenGuide: String;
begin
  Result := MsgText('PrintScreenGuideWhat') + #13#10#13#10 +
            MsgText('PrintScreenGuideCheck') + #13#10#13#10 +
            MsgText('PrintScreenGuideRevert') + #13#10#13#10 +
            MsgText('PrintScreenGuideFinal');
end;

procedure InitializeWizard;
begin
  PrintScreenPage := CreateOutputMsgPage(
    wpSelectTasks,
    MsgText('PrintScreenPageTitle'),
    MsgText('PrintScreenPageSubtitle'),
    PrintScreenGuide);
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PrintScreenPage <> nil) and
            (PageID = PrintScreenPage.ID) and
            (not PrintScreenTaskSelected);
end;

// Toma Impr Pant para esta cuenta: respalda primero y solo después escribe 0.
// Nunca sobrescribe un respaldo activo ni reescribe el valor en una
// actualización; con la tarea desmarcada no crea registro.
procedure TakePrintScreen;
var
  Value: Cardinal;
  Exists: Boolean;
  WasPresentValue: Cardinal;
  ReadOk: Boolean;
begin
  PrintScreenOutcome := 'skipped';
  if not PrintScreenTaskSelected then
  begin
    LogPS('LogTaskUnchecked');
    Exit;
  end;
  MigrateLegacyPrintScreenRecord;
  if PolicyBlocksPrintScreen then
  begin
    PrintScreenOutcome := 'blocked';
    LogPS('LogPolicyBlocked');
    Exit;
  end;
  if PrintScreenRecordIsActive then
  begin
    PrintScreenOutcome := 'owned';
    LogPS('LogAlreadyOwned');
    Exit;
  end;
  if not ReadPrintScreenValue(Value, Exists) then
  begin
    PrintScreenOutcome := 'unverified';
    LogPS('LogReadFailed');
    Exit;
  end;
  // Si ya era 0 no hay cambio que hacer ni que restaurar: no se reclama.
  if Exists and (Value = 0) then
  begin
    PrintScreenOutcome := 'already-zero';
    LogPS('LogAlreadyZero');
    Exit;
  end;
  if Exists then
    WasPresentValue := 1
  else
    WasPresentValue := 0;
  if not WritePrintScreenRecord(WasPresentValue, Value, 'installer') then
  begin
    ClearPrintScreenRecord;
    PrintScreenOutcome := 'failed';
    LogPS('LogBackupWriteFailed');
    Exit;
  end;
  if not RegWriteDWordValue(HKCU, PrintScreenKeySubKey, PrintScreenKeyName, 0) then
  begin
    ClearPrintScreenRecord;
    PrintScreenOutcome := 'failed';
    LogPS('LogValueWriteFailed');
    Exit;
  end;
  ReadOk := ReadPrintScreenValue(Value, Exists);
  if ReadOk and Exists and (Value = 0) then
  begin
    PrintScreenOutcome := 'applied';
    LogPS('LogApplied');
  end
  else if not ReadOk then
  begin
    // Podría haberse escrito: se conserva el respaldo activo.
    PrintScreenOutcome := 'unverified';
    LogPS('LogRereadFailed');
  end
  else
  begin
    RegWriteDWordValue(HKCU, PrintScreenRecordSubKey, 'Active', 0);
    RegWriteStringValue(HKCU, PrintScreenRecordSubKey, 'LastChange', 'mismatch');
    PrintScreenOutcome := 'mismatch';
    LogPS('LogMismatch');
  end;
end;

// Aviso común: en silencio deja constancia en el registro y en el log; en
// interactivo muestra el mensaje. El valor de Windows no se toca nunca aquí.
procedure ReportPrintScreenProblem(const Message, LastChange: String; NewRecord: Boolean);
begin
  LogMessage(Message);
  if WizardSilent then
  begin
    if NewRecord then
    begin
      RegWriteDWordValue(HKCU, PrintScreenRecordSubKey, 'Active', 0);
      RegWriteStringValue(HKCU, PrintScreenRecordSubKey, 'LastChange', LastChange);
    end;
  end
  else
    MsgBox(Message, mbInformation, MB_OK);
end;

// Restauración condicional: solo si el valor actual sigue siendo el escrito
// por Capturador (WrittenValue). Si no coincide o no se puede leer, no se
// toca y se avisa. Nunca se ofrece «restaurar de todos modos».
procedure RestorePrintScreenValue;
var
  Active: Cardinal;
  WasPresentValue: Cardinal;
  PreviousValue: Cardinal;
  WrittenValue: Cardinal;
  Current: Cardinal;
  CurrentExists: Boolean;
  NewRecord: Boolean;
  HasRecord: Boolean;
  Restored: Boolean;
begin
  NewRecord := False;
  HasRecord := False;
  WasPresentValue := 0;
  PreviousValue := 0;
  WrittenValue := 0;

  // Registro nuevo (canónico).
  if RegValueExists(HKCU, PrintScreenRecordSubKey, 'Active') or
     RegValueExists(HKCU, PrintScreenRecordSubKey, 'Schema') or
     RegValueExists(HKCU, PrintScreenRecordSubKey, 'WasPresent') then
  begin
    NewRecord := True;
    if not RegQueryDWordValue(HKCU, PrintScreenRecordSubKey, 'Active', Active) then
    begin
      ReportPrintScreenProblem(MsgText('MsgNoActiveValue'), 'unreadable', True);
      Exit;
    end;
    if Active = 0 then
    begin
      LogPS('LogBackupInactive');
      Exit;
    end;
    HasRecord := True;
    if not RegQueryDWordValue(HKCU, PrintScreenRecordSubKey, 'WasPresent', WasPresentValue) then
    begin
      ReportPrintScreenProblem(MsgText('MsgNoWasPresent'), 'unreadable', True);
      Exit;
    end;
    if WasPresentValue <> 0 then
    begin
      if not RegQueryDWordValue(HKCU, PrintScreenRecordSubKey, 'PreviousValue', PreviousValue) then
      begin
        ReportPrintScreenProblem(MsgText('MsgIncompleteBackup'), 'unreadable', True);
        Exit;
      end;
    end;
    // Compatibilidad: un registro antiguo sin WrittenValue escribió 0.
    if not RegQueryDWordValue(HKCU, PrintScreenRecordSubKey, 'WrittenValue', WrittenValue) then
      WrittenValue := 0;
  end
  // Compatibilidad con la clave antigua del instalador.
  else if RegQueryDWordValue(HKCU, PrintScreenLegacySubKey, 'WasPresent', WasPresentValue) then
  begin
    HasRecord := True;
    WrittenValue := 0;
    if WasPresentValue <> 0 then
    begin
      if not RegQueryDWordValue(HKCU, PrintScreenLegacySubKey, 'PreviousValue', PreviousValue) then
      begin
        ReportPrintScreenProblem(MsgText('MsgIncompleteLegacyBackup'), 'unreadable', False);
        Exit;
      end;
    end;
  end;

  if not HasRecord then
  begin
    LogPS('LogNoBackup');
    Exit;
  end;

  if not ReadPrintScreenValue(Current, CurrentExists) then
  begin
    ReportPrintScreenProblem(MsgText('MsgCannotReadCurrent'), 'unreadable', NewRecord);
    Exit;
  end;

  // Ya restaurado: el actual coincide con el previo (o sigue sin existir).
  if ((WasPresentValue = 0) and (not CurrentExists)) or
     ((WasPresentValue <> 0) and CurrentExists and (Current = PreviousValue)) then
  begin
    ClearPrintScreenRecord;
    ClearLegacyPrintScreenRecord;
    LogPS('LogAlreadyRestored');
    Exit;
  end;

  // Actual == escrito: restaurar el previo sin preguntar, releer y verificar.
  if CurrentExists and (Current = WrittenValue) then
  begin
    if WasPresentValue <> 0 then
      Restored := RegWriteDWordValue(HKCU, PrintScreenKeySubKey, PrintScreenKeyName, PreviousValue)
    else
      Restored := RegDeleteValue(HKCU, PrintScreenKeySubKey, PrintScreenKeyName);
    if not Restored then
    begin
      LogPS('LogRestoreWriteFailed');
      if not WizardSilent then
        MsgBox(MsgText('MsgRestoreFailed'), mbError, MB_OK);
      Exit;
    end;
    if not ReadPrintScreenValue(Current, CurrentExists) then
    begin
      LogPS('LogRestoreRereadFailed');
      if not WizardSilent then
        MsgBox(MsgText('MsgRestoreUnverified'), mbInformation, MB_OK);
      Exit;
    end;
    if ((WasPresentValue <> 0) and CurrentExists and (Current = PreviousValue)) or
       ((WasPresentValue = 0) and (not CurrentExists)) then
    begin
      ClearPrintScreenRecord;
      ClearLegacyPrintScreenRecord;
      LogPS('LogRestored');
    end
    else
    begin
      LogPS('LogRestoreUnconfirmed');
      if not WizardSilent then
        MsgBox(MsgText('MsgRestoreUnexpected'), mbInformation, MB_OK);
    end;
  end
  else
  begin
    // Difieren: no se toca el valor. En silencio queda constancia en el registro.
    LogPS('LogValueMismatch');
    if WizardSilent then
    begin
      if NewRecord then
      begin
        RegWriteDWordValue(HKCU, PrintScreenRecordSubKey, 'Active', 0);
        RegWriteStringValue(HKCU, PrintScreenRecordSubKey, 'LastChange', 'mismatch');
      end;
    end
    else
      MsgBox(MsgText('MsgCurrentNotOurs'), mbInformation, MB_OK);
  end;
end;

procedure CheckPrintScreenAfterInstall;
var
  Value: Cardinal;
  Exists: Boolean;
begin
  if PrintScreenOutcome = 'skipped' then
    Exit;
  if PrintScreenOutcome = 'blocked' then
  begin
    LogPS('LogPolicyZero');
    if not WizardSilent then
      MsgBox(MsgText('MsgPolicyBlocked'), mbInformation, MB_OK);
    Exit;
  end;
  if PrintScreenOutcome = 'owned' then
  begin
    LogPS('LogHadBackup');
    Exit;
  end;
  if PrintScreenOutcome = 'already-zero' then
  begin
    LogPS('LogNothingToChange');
    Exit;
  end;
  if PrintScreenOutcome = 'failed' then
  begin
    if not WizardSilent then
      MsgBox(MsgText('MsgWriteFailed'), mbError, MB_OK);
    Exit;
  end;
  if PrintScreenOutcome = 'mismatch' then
  begin
    if not WizardSilent then
      MsgBox(MsgText('MsgChangedAfterWrite'), mbInformation, MB_OK);
    Exit;
  end;
  if PrintScreenOutcome = 'unverified' then
  begin
    if not WizardSilent then
      MsgBox(MsgText('MsgNotConfirmed'), mbError, MB_OK);
    Exit;
  end;
  if ReadPrintScreenValue(Value, Exists) and Exists and (Value = 0) then
    LogPS('LogConfirmed')
  else
  begin
    LogPS('LogNotConfirmed');
    if not WizardSilent then
      MsgBox(MsgText('MsgNotConfirmed'), mbError, MB_OK);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
  begin
    RecordInstallerLanguage;
    TakePrintScreen;
  end
  else if CurStep = ssPostInstall then
    CheckPrintScreenAfterInstall;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  RunValue: String;
  Expected: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    // No borrar un valor ajeno: solo el que la app escribe para este ejecutable.
    Expected := '"' + ExpandConstant('{app}\capturador.exe') + '"';
    if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Capturador', RunValue) then
    begin
      if (CompareText(RunValue, Expected) = 0) or
         (CompareText(RunValue, Expected + ' --background') = 0) then
        RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Capturador');
    end;
    ClearInstallerLanguage;
  end
  else if CurUninstallStep = usPostUninstall then
    // Después del desinstalador de Inno: restaura el valor previo aunque una
    // entrada antigua de uninsdeletevalue lo borrara durante la desinstalación.
    RestorePrintScreenValue;
end;
