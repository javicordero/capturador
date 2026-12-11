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
; pide elevación. No tiene [UninstallDelete] y no borra datos de usuario. Al
; desinstalar, y solo si HKCU\...\Run\Capturador apunta exactamente a este
; ejecutable, borra ese valor de inicio automático creado por la app bajo
; consentimiento.
;
; La tarea "printscreen" está marcada por defecto. Tras instalar, si sigue
; marcada, se ejecuta `capturador.exe --setup-printscreen` (src/main.rs ->
; src/printscreen_setup.rs), que explica el estado, abre Configuración solo si
; el usuario pulsa el botón y pide una comprobación física sin anunciar éxito.

#define AppName "Capturador"
#define AppVersion "0.1.0"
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
InfoAfterFile=impr-pant-guia.txt
UninstallDisplayName={#AppName} {#AppVersion} (x64)
; Sin SetupIconFile: no hay un .ico de marca en el repositorio. El instalador,
; los accesos y el desinstalador usan el icono del ejecutable.
UninstallDisplayIcon={app}\{#AppExeName}
VersionInfoVersion={#AppVersion}.0
VersionInfoProductVersion={#AppVersion}.0
VersionInfoCompany={#AppPublisher}
VersionInfoDescription=Instalador de {#AppName}
VersionInfoProductName={#AppName}
; Firma Authenticode opcional, pendiente de certificado y de configurar un
; SignTool llamado "signtool". No activar hasta probarlo (ver README):
;SignTool=signtool
;SignedUninstaller=yes

[Languages]
; Un solo idioma: evita el diálogo de selección y mantiene coherentes los
; textos propios del script (la app puede seguir en español o inglés).
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
; Marcada por defecto SOLO aquí, en el instalador (Inno marca por defecto las
; tareas sin "unchecked"). UsePreviousTasks=no evita que una instalación
; anterior la recuerde desmarcada. La app no toma Impr Pant por su cuenta al
; arrancar: solo mantiene o libera un cambio que ya sea suyo; la toma es esta
; tarea o una acción explícita en Ajustes.
Name: "printscreen"; Description: "Usar Capturador como aplicación predeterminada para Impr Pant (Capturador debe estar abierto)"; GroupDescription: "Integración con Windows:"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "TERCEROS.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "impr-pant-guia.txt"; DestDir: "{app}"; DestName: "Guia-ImprPant.txt"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Comment: "{#AppName}"
; IconFilename: sin .ico de marca se reutiliza el icono del ejecutable; el
; .txt por defecto mostraría el icono del editor de texto.
Name: "{group}\Guía de Impr Pant"; Filename: "{app}\Guia-ImprPant.txt"; IconFilename: "{app}\{#AppExeName}"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Run]
; El flag está implementado en src/main.rs (se atiende antes de crear ninguna
; ventana) y en src/printscreen_setup.rs. Solo se ofrece si la tarea
; printscreen sigue marcada; skipifsilent evita cualquier automatización en
; /SILENT. No escribe el ajuste de Windows ni anuncia éxito.
Filename: "{app}\{#AppExeName}"; Parameters: "--setup-printscreen"; WorkingDir: "{app}"; Description: "Continuar con la configuración de Impr Pant (guía de Capturador)"; Tasks: printscreen; Flags: postinstall nowait skipifsilent
; Opcional y desmarcado. Capturador solo intercepta Impr Pant mientras el
; proceso está abierto; tras la guía hay que abrirlo para la prueba física.
Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"; Description: "Abrir Capturador para comprobar Impr Pant"; Flags: postinstall nowait skipifsilent unchecked

[Code]
const
  PrintScreenKeyName = 'PrintScreenKeyForSnippingEnabled';
  PrintScreenKeySubKey = 'Control Panel\Keyboard';
  PrintScreenRecordSubKey = 'Software\Capturador\PrintScreen';
  PrintScreenLegacySubKey = 'Software\Capturador\Installer';
  ExplorerPolicySubKey = 'SOFTWARE\Policies\Microsoft\Windows\Explorer';
  PrintScreenPolicyName = 'MakePrintScreenKeyYieldable';

var
  PrintScreenPage: TOutputMsgWizardPage;
  // Resultado del intento de instalación: 'skipped', 'blocked', 'owned',
  // 'already-zero', 'applied', 'unverified', 'mismatch' o 'failed'.
  PrintScreenOutcome: String;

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
    Log('Impr Pant: ya existe el registro nuevo; no se migra la clave antigua.');
    Exit;
  end;
  if not RegQueryDWordValue(HKCU, PrintScreenLegacySubKey, 'WasPresent', WasPresentValue) then
    Exit;
  PreviousValue := 0;
  if WasPresentValue <> 0 then
  begin
    if not RegQueryDWordValue(HKCU, PrintScreenLegacySubKey, 'PreviousValue', PreviousValue) then
    begin
      Log('Impr Pant: clave antigua incoherente (WasPresent=1 sin PreviousValue); no se migra.');
      Exit;
    end;
  end;
  if WritePrintScreenRecord(WasPresentValue, PreviousValue, 'legacy-installer') then
  begin
    ClearLegacyPrintScreenRecord;
    Log('Impr Pant: respaldo antiguo migrado como Origin=legacy-installer.');
  end
  else
  begin
    ClearPrintScreenRecord;
    Log('Impr Pant: falló la migración; se conserva la clave antigua.');
  end;
end;

function PrintScreenTaskSelected: Boolean;
begin
  Result := WizardIsTaskSelected('printscreen');
end;

function PrintScreenGuide: String;
begin
  Result :=
    'Qué hace esta opción' + #13#10 +
    'Capturador registra Impr Pant para esta cuenta de Windows solo mientras el proceso está abierto. ' +
    'Si dejas marcada la casilla de Impr Pant, este instalador desactiva para tu cuenta el interruptor de Windows que abre Recortes con Impr Pant (HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled = 0) solo si la directiva del equipo lo permite. ' +
    'Antes guarda el valor que tuvieras en HKCU\Software\Capturador\PrintScreen; ese respaldo no se borra al eliminar los datos de la aplicación y no se sobrescribe en una actualización. ' +
    'Al desinstalar se restaura ese valor (o se elimina si no existía) solo si el ajuste actual sigue siendo el que escribió Capturador; si lo cambiaste tú, no se toca y se avisa. ' +
    'El arranque de Capturador no vuelve a desactivar Impr Pant por su cuenta. ' +
    'Si desmarcas la casilla, no se escribe nada. ' +
    'También puedes cambiarlo a mano en Configuración → Accesibilidad → Teclado.' + #13#10 + #13#10 +
    'Al terminar, se ofrecerá abrir la guía de Capturador (marcada por defecto). ' +
    'Esa guía abre Configuración solo si pulsas «Abrir Accesibilidad» y después te pide comprobar la tecla; no anuncia éxito.' + #13#10 + #13#10 +
    'Cómo comprobarlo (el instalador no puede confirmarlo)' + #13#10 +
    '1. Termina la instalación y sigue la guía de Capturador.' + #13#10 +
    '2. Abre Capturador y déjalo abierto.' + #13#10 +
    '3. Abre otra aplicación y pulsa Impr Pant.' + #13#10 +
    '4. Debe aparecer el selector de Capturador. Si aparece Recortes, el interruptor de Windows sigue activo, una directiva del equipo bloquea la tecla o hay otra aplicación usándola.' + #13#10 +
    '5. Revisa en el panel de Capturador si el registro del atajo aparece aceptado; si falló, usa Reintentar en Ajustes → Atajos de teclado.' + #13#10 + #13#10 +
    'Cómo revertirlo' + #13#10 +
    'Cierra Capturador y vuelve a activar «Usar Impr Pant para abrir la captura de pantalla» en Configuración → Accesibilidad → Teclado. Capturador no volverá a desactivarlo sin tu aprobación. ' +
    'Desinstalar Capturador restaura el valor anterior (o lo elimina si no existía) solo si el actual sigue siendo el escrito por Capturador; si no coincide, avisa y no lo toca. No se desinstala Recortes ni se modifica Win+Mayús+S.' + #13#10 + #13#10 +
    'Si no quieres tocar la configuración de Windows, vuelve a la página anterior y desmarca la casilla.';
end;

procedure InitializeWizard;
begin
  PrintScreenPage := CreateOutputMsgPage(
    wpSelectTasks,
    'Impr Pant con Capturador',
    'Revisa esta explicación antes de continuar. Con la casilla marcada, el instalador desactivará el interruptor de Recortes para tu cuenta.',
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
    Log('Impr Pant: tarea desmarcada; no se toca el registro.');
    Exit;
  end;
  MigrateLegacyPrintScreenRecord;
  if PolicyBlocksPrintScreen then
  begin
    PrintScreenOutcome := 'blocked';
    Log('Impr Pant: directiva de equipo bloqueante; no se escribe el valor de usuario.');
    Exit;
  end;
  if PrintScreenRecordIsActive then
  begin
    PrintScreenOutcome := 'owned';
    Log('Impr Pant: ya hay un respaldo activo; no se sobrescribe ni se reescribe el valor.');
    Exit;
  end;
  if not ReadPrintScreenValue(Value, Exists) then
  begin
    PrintScreenOutcome := 'unverified';
    Log('Impr Pant: no se pudo leer el valor actual; no se escribe.');
    Exit;
  end;
  // Si ya era 0 no hay cambio que hacer ni que restaurar: no se reclama.
  if Exists and (Value = 0) then
  begin
    PrintScreenOutcome := 'already-zero';
    Log('Impr Pant: el valor ya era 0; no se crea respaldo ni se escribe.');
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
    Log('Impr Pant: no se pudo escribir el respaldo; no se escribe el valor de usuario.');
    Exit;
  end;
  if not RegWriteDWordValue(HKCU, PrintScreenKeySubKey, PrintScreenKeyName, 0) then
  begin
    ClearPrintScreenRecord;
    PrintScreenOutcome := 'failed';
    Log('Impr Pant: falló la escritura de PrintScreenKeyForSnippingEnabled; se descarta el respaldo.');
    Exit;
  end;
  ReadOk := ReadPrintScreenValue(Value, Exists);
  if ReadOk and Exists and (Value = 0) then
  begin
    PrintScreenOutcome := 'applied';
    Log('Impr Pant: PrintScreenKeyForSnippingEnabled = 0 escrito y confirmado.');
  end
  else if not ReadOk then
  begin
    // Podría haberse escrito: se conserva el respaldo activo.
    PrintScreenOutcome := 'unverified';
    Log('Impr Pant: no se pudo releer el valor tras escribirlo; se conserva el respaldo.');
  end
  else
  begin
    RegWriteDWordValue(HKCU, PrintScreenRecordSubKey, 'Active', 0);
    RegWriteStringValue(HKCU, PrintScreenRecordSubKey, 'LastChange', 'mismatch');
    PrintScreenOutcome := 'mismatch';
    Log('Impr Pant: la relectura no devolvió 0; el respaldo se marca inactivo.');
  end;
end;

// Aviso común: en silencio deja constancia en el registro y en el log; en
// interactivo muestra el mensaje. El valor de Windows no se toca nunca aquí.
procedure ReportPrintScreenProblem(const Message, LastChange: String; NewRecord: Boolean);
begin
  Log('Impr Pant: ' + Message);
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
      ReportPrintScreenProblem('El registro de respaldo no tiene un Active legible; no se restaura nada.', 'unreadable', True);
      Exit;
    end;
    if Active = 0 then
    begin
      Log('Impr Pant: el registro de respaldo está inactivo; no se restaura nada.');
      Exit;
    end;
    HasRecord := True;
    if not RegQueryDWordValue(HKCU, PrintScreenRecordSubKey, 'WasPresent', WasPresentValue) then
    begin
      ReportPrintScreenProblem('El registro de respaldo no tiene WasPresent; no se restaura nada.', 'unreadable', True);
      Exit;
    end;
    if WasPresentValue <> 0 then
    begin
      if not RegQueryDWordValue(HKCU, PrintScreenRecordSubKey, 'PreviousValue', PreviousValue) then
      begin
        ReportPrintScreenProblem('El respaldo está incompleto (WasPresent=1 sin PreviousValue); no se restaura nada.', 'unreadable', True);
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
        ReportPrintScreenProblem('El respaldo antiguo está incompleto (WasPresent=1 sin PreviousValue); no se restaura nada.', 'unreadable', False);
        Exit;
      end;
    end;
  end;

  if not HasRecord then
  begin
    Log('Impr Pant: no hay respaldo; no se restaura nada.');
    Exit;
  end;

  if not ReadPrintScreenValue(Current, CurrentExists) then
  begin
    ReportPrintScreenProblem('No se pudo leer el ajuste actual de Impr Pant; no se ha cambiado nada.', 'unreadable', NewRecord);
    Exit;
  end;

  // Ya restaurado: el actual coincide con el previo (o sigue sin existir).
  if ((WasPresentValue = 0) and (not CurrentExists)) or
     ((WasPresentValue <> 0) and CurrentExists and (Current = PreviousValue)) then
  begin
    ClearPrintScreenRecord;
    ClearLegacyPrintScreenRecord;
    Log('Impr Pant: el valor ya estaba restaurado; se limpia el respaldo sin escribir.');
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
      Log('Impr Pant: falló la restauración del valor previo; se conserva el respaldo.');
      if not WizardSilent then
        MsgBox('No se pudo restaurar el ajuste anterior de Impr Pant; el respaldo se conserva. Puedes cambiarlo a mano en Configuración → Accesibilidad → Teclado.', mbError, MB_OK);
      Exit;
    end;
    if not ReadPrintScreenValue(Current, CurrentExists) then
    begin
      Log('Impr Pant: no se pudo releer el valor restaurado; se conserva el respaldo.');
      if not WizardSilent then
        MsgBox('No se pudo verificar la restauración del ajuste de Impr Pant; el respaldo se conserva. Revisa Configuración → Accesibilidad → Teclado.', mbInformation, MB_OK);
      Exit;
    end;
    if ((WasPresentValue <> 0) and CurrentExists and (Current = PreviousValue)) or
       ((WasPresentValue = 0) and (not CurrentExists)) then
    begin
      ClearPrintScreenRecord;
      ClearLegacyPrintScreenRecord;
      Log('Impr Pant: valor previo restaurado y verificado; respaldo limpiado.');
    end
    else
    begin
      Log('Impr Pant: la relectura no confirma la restauración; se conserva el respaldo.');
      if not WizardSilent then
        MsgBox('El ajuste de Impr Pant no quedó como se esperaba; el respaldo se conserva. Revisa Configuración → Accesibilidad → Teclado.', mbInformation, MB_OK);
    end;
  end
  else
  begin
    // Difieren: no se toca el valor. En silencio queda constancia en el registro.
    Log('Impr Pant: el valor actual no es el escrito por Capturador; no se toca.');
    if WizardSilent then
    begin
      if NewRecord then
      begin
        RegWriteDWordValue(HKCU, PrintScreenRecordSubKey, 'Active', 0);
        RegWriteStringValue(HKCU, PrintScreenRecordSubKey, 'LastChange', 'mismatch');
      end;
    end
    else
      MsgBox('El ajuste actual de Impr Pant no es el que escribió Capturador, así que no se ha restaurado. Puedes cambiarlo en Configuración → Accesibilidad → Teclado.', mbInformation, MB_OK);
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
    Log('Impr Pant: directiva MakePrintScreenKeyYieldable = 0; no se escribió el valor de usuario.');
    if not WizardSilent then
      MsgBox('La directiva de equipo «Hacer que la tecla Imprimir pantalla sea reasignable» está deshabilitada (MakePrintScreenKeyYieldable = 0), así que no se ha cambiado el ajuste de Impr Pant de tu cuenta: Windows seguiría reteniendo la tecla. Pide a quien administra el equipo que revise esa directiva o elige otro atajo en Capturador.', mbInformation, MB_OK);
    Exit;
  end;
  if PrintScreenOutcome = 'owned' then
  begin
    Log('Impr Pant: había un respaldo activo; no se ha reescrito el valor de usuario.');
    Exit;
  end;
  if PrintScreenOutcome = 'already-zero' then
  begin
    Log('Impr Pant: el valor ya era 0; no había nada que cambiar.');
    Exit;
  end;
  if PrintScreenOutcome = 'failed' then
  begin
    if not WizardSilent then
      MsgBox('No se pudo escribir el ajuste de Impr Pant. Revisa HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled o cámbialo a mano en Configuración → Accesibilidad → Teclado.', mbError, MB_OK);
    Exit;
  end;
  if PrintScreenOutcome = 'mismatch' then
  begin
    if not WizardSilent then
      MsgBox('El ajuste de Impr Pant cambió justo después de escribirlo, así que Capturador no lo dará por suyo ni lo restaurará al desinstalar. Revisa Configuración → Accesibilidad → Teclado.', mbInformation, MB_OK);
    Exit;
  end;
  if PrintScreenOutcome = 'unverified' then
  begin
    if not WizardSilent then
      MsgBox('No se pudo confirmar que el interruptor de Impr Pant quedara desactivado. Revisa HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled o desactívalo a mano en Configuración → Accesibilidad → Teclado.', mbError, MB_OK);
    Exit;
  end;
  if ReadPrintScreenValue(Value, Exists) and Exists and (Value = 0) then
    Log('Impr Pant: PrintScreenKeyForSnippingEnabled = 0 confirmado tras la instalación.')
  else
  begin
    Log('Impr Pant: no se pudo confirmar PrintScreenKeyForSnippingEnabled = 0.');
    if not WizardSilent then
      MsgBox('No se pudo confirmar que el interruptor de Impr Pant quedara desactivado. Revisa HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled o desactívalo a mano en Configuración → Accesibilidad → Teclado.', mbError, MB_OK);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
    TakePrintScreen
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
      if CompareText(RunValue, Expected) = 0 then
        RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Capturador');
    end;
  end
  else if CurUninstallStep = usPostUninstall then
    // Después del desinstalador de Inno: restaura el valor previo aunque una
    // entrada antigua de uninsdeletevalue lo borrara durante la desinstalación.
    RestorePrintScreenValue;
end;
