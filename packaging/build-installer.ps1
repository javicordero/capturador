param(
    [string]$Iscc = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'

# Raíz del repositorio: este script vive en packaging\.
$RepoRoot = Split-Path $PSScriptRoot -Parent
Set-Location $RepoRoot

# Ejecuta un comando nativo sin que su salida por stderr (cargo, ISCC) aborte el
# script por ErrorActionPreference = 'Stop'. Deja el código en NativeExitCode.
function Invoke-Native {
    param([scriptblock]$Command)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $Command
    } finally {
        $ErrorActionPreference = $previous
    }
    $script:NativeExitCode = $LASTEXITCODE
}

if (-not $SkipBuild) {
    Write-Host 'Compilando binario release: cargo build --release --locked'
    Invoke-Native { cargo build --release --locked }
    if ($script:NativeExitCode -ne 0) {
        Write-Error "cargo build falló con código $script:NativeExitCode." -ErrorAction Continue
        exit $script:NativeExitCode
    }
}

# Localiza ISCC.exe: parámetro, instalación por usuario, instalaciones
# compartidas y, por último, PATH.
$isccPath = $null
if ($Iscc) {
    if (Test-Path -LiteralPath $Iscc -PathType Leaf) {
        $isccPath = (Resolve-Path -LiteralPath $Iscc).Path
    } else {
        Write-Error "No existe el ISCC indicado: $Iscc" -ErrorAction Continue
        exit 1
    }
} else {
    $candidates = @()
    if ($env:LOCALAPPDATA) {
        $candidates += Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'
    }
    if (${env:ProgramFiles(x86)}) {
        $candidates += Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
    }
    if ($env:ProgramFiles) {
        $candidates += Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'
    }
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $isccPath = $candidate
            break
        }
    }
    if (-not $isccPath) {
        $command = Get-Command iscc -ErrorAction SilentlyContinue
        if ($command) {
            $isccPath = $command.Source
        }
    }
    if (-not $isccPath) {
        Write-Error 'No se encontró ISCC.exe. Instala Inno Setup 6 o pasa -Iscc <ruta>.' -ErrorAction Continue
        exit 1
    }
}

Write-Host "Compilando instalador con ISCC: $isccPath"
Invoke-Native { & $isccPath 'packaging\capturador.iss' }
if ($script:NativeExitCode -ne 0) {
    Write-Error "ISCC falló con código $script:NativeExitCode." -ErrorAction Continue
    exit $script:NativeExitCode
}

# Artefacto más reciente generado en packaging\out\.
$outDir = Join-Path $RepoRoot 'packaging\out'
$artifact = $null
if (Test-Path -LiteralPath $outDir) {
    $artifact = Get-ChildItem -LiteralPath $outDir -Filter '*.exe' -File |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
}
if (-not $artifact) {
    Write-Error "ISCC terminó bien pero no hay ningún .exe en $outDir." -ErrorAction Continue
    exit 1
}

$hash = (Get-FileHash -LiteralPath $artifact.FullName -Algorithm SHA256).Hash
Write-Host ''
Write-Host 'Instalador generado:'
Write-Host ("  FullName: {0}" -f $artifact.FullName)
Write-Host ("  Length:   {0}" -f $artifact.Length)
Write-Host ("  SHA256:   {0}" -f $hash)
exit 0
