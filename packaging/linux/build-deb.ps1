# Windows-side structural check of the Capturador .deb builder.
#
# This does NOT build an installable package: it stages only the desktop
# metadata, the hicolor icons, the AppStream file and a README payload (there
# is deliberately no usr/bin/capturador), then writes a real ar(5) archive
# with debian-binary, control.tar.gz and data.tar.gz using Windows tar
# (libarchive/bsdtar) and validates the result by reading it back.
#
# The installable .deb, with the compiled Linux binary, is built on Linux by
# packaging/linux/build-deb.sh.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File packaging\linux\build-deb.ps1
#   ... -OutputDir C:\temp\deb -KeepStage
param(
    [string]$OutputDir = '',
    [string]$Maintainer = 'Javier Cordero <javicordero@users.noreply.github.com>',
    [switch]$KeepStage
)

$ErrorActionPreference = 'Stop'
$LF = [string][char]10

$AppId = 'com.capturador.Capturador'
$AppName = 'capturador'
$TestPackage = 'capturador-structure-test'
$RepoRoot = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$CargoToml = Join-Path $RepoRoot 'Cargo.toml'

function Get-CargoPackageField {
    param([string]$Key)
    $text = Get-Content -LiteralPath $CargoToml -Raw
    $package = [regex]::Match($text, '(?ms)^\s*\[package\]\s*(.*?)(?=^\s*\[|\z)')
    if (-not $package.Success) { throw "no [package] table in $CargoToml" }
    $field = [regex]::Match($package.Groups[1].Value, '(?m)^\s*' + [regex]::Escape($Key) + '\s*=\s*"([^"]+)"')
    if (-not $field.Success) { return '' }
    return $field.Groups[1].Value
}

function Write-TextFile {
    param([string]$Path, [string]$Text)
    $dir = Split-Path $Path -Parent
    if ($dir -and -not (Test-Path -LiteralPath $dir)) {
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
    }
    $crlf = [string][char]13 + [char]10
    $normalized = $Text.Replace($crlf, $LF)
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($Path, $normalized, $utf8)
}

function New-TarGz {
    param([string]$SourceDir, [string]$Destination)
    if (Test-Path -LiteralPath $Destination) { Remove-Item -LiteralPath $Destination -Force }
    Push-Location -LiteralPath $SourceDir
    try {
        & tar -czf $Destination .
        if ($LASTEXITCODE -ne 0) { throw "tar failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

function Write-ArArchive {
    param([string]$Path, [string[]]$Members)
    # 0 keeps the archive deterministic; SOURCE_DATE_EPOCH wins when set.
    $mtime = if ($env:SOURCE_DATE_EPOCH) { $env:SOURCE_DATE_EPOCH } else { '0' }
    $stream = [System.IO.File]::Create($Path)
    try {
        $magic = [System.Text.Encoding]::ASCII.GetBytes('!<arch>' + $LF)
        $stream.Write($magic, 0, $magic.Length)
        foreach ($member in $Members) {
            $data = [System.IO.File]::ReadAllBytes($member)
            $name = [System.IO.Path]::GetFileName($member)
            $header = '{0,-16}{1,-12}{2,-6}{3,-6}{4,-8}{5,-10}' -f $name, $mtime, 0, 0, '100644', $data.Length
            # ar(5) header magic is a backtick followed by a newline.
            $header = $header + [char]0x60 + [char]0x0A
            $headerBytes = [System.Text.Encoding]::ASCII.GetBytes($header)
            if ($headerBytes.Length -ne 60) {
                throw "ar header is $($headerBytes.Length) bytes, expected 60"
            }
            $stream.Write($headerBytes, 0, 60)
            $stream.Write($data, 0, $data.Length)
            if ($data.Length % 2 -eq 1) { $stream.WriteByte([byte]0x0A) }
        }
    } finally {
        $stream.Dispose()
    }
}

function Read-ArArchive {
    param([string]$Path)
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    $magic = [System.Text.Encoding]::ASCII.GetString($bytes, 0, 8)
    if ($magic -ne ('!<arch>' + $LF)) { throw "not an ar archive: $Path" }
    $pos = 8
    $members = New-Object 'System.Collections.Specialized.OrderedDictionary'
    while ($pos -lt $bytes.Length) {
        if ($pos + 60 -gt $bytes.Length) { throw 'truncated ar header' }
        $header = [System.Text.Encoding]::ASCII.GetString($bytes, $pos, 60)
        $pos += 60
        $name = $header.Substring(0, 16).Trim()
        if ($name.EndsWith('/')) { $name = $name.Substring(0, $name.Length - 1) }
        $size = [int]$header.Substring(48, 10).Trim()
        if ($pos + $size -gt $bytes.Length) { throw "truncated ar member: $name" }
        $data = New-Object byte[] $size
        [Array]::Copy($bytes, $pos, $data, 0, $size)
        $members[$name] = $data
        $pos += $size
        if ($size % 2 -eq 1) { $pos++ }
    }
    return $members
}

$Version = Get-CargoPackageField -Key 'version'
if (-not $Version) { throw "no [package] version in $CargoToml" }
$ReleaseDate = (Get-Date).ToUniversalTime().ToString('yyyy-MM-dd')
if ($env:SOURCE_DATE_EPOCH) {
    $epoch = [long]$env:SOURCE_DATE_EPOCH
    $ReleaseDate = ([datetime]'1970-01-01').ToUniversalTime().AddSeconds($epoch).ToString('yyyy-MM-dd')
}

if (-not $OutputDir) { $OutputDir = Join-Path $PSScriptRoot 'out' }
$StageRoot = Join-Path $OutputDir 'structure-test'
$DataDir = Join-Path $StageRoot 'data'
$ControlDir = Join-Path $StageRoot 'control'
if (Test-Path -LiteralPath $StageRoot) { Remove-Item -LiteralPath $StageRoot -Recurse -Force }
New-Item -ItemType Directory -Path $DataDir, $ControlDir -Force | Out-Null

Write-Host "Staging structure-test payload for Capturador $Version in $StageRoot"

function Assert-DesktopEntry {
    param([string]$Path)
    $entries = @{}
    $inMain = $false
    foreach ($line in Get-Content -LiteralPath $Path) {
        if ($line -match '^\[Desktop Entry\]$') { $inMain = $true; continue }
        if ($line -match '^\[') { $inMain = $false; continue }
        if ($inMain -and $line -match '^([A-Za-z0-9-]+(\[[^]]+\])?)=(.*)$') {
            $entries[$matches[1]] = $matches[3]
        }
    }
    foreach ($key in 'Type', 'Name', 'Exec', 'Icon', 'Terminal', 'Categories', 'StartupWMClass') {
        if (-not $entries.ContainsKey($key)) { throw "desktop entry missing $key" }
    }
    if ($entries['Type'] -ne 'Application') { throw 'desktop Type is not Application' }
    if ($entries['Terminal'] -ne 'false') { throw 'desktop Terminal is not false' }
    if ($entries['Exec'] -ne $AppName) { throw "desktop Exec is $($entries['Exec'])" }
    if ($entries['Icon'] -ne $AppName) { throw "desktop Icon is $($entries['Icon'])" }
    if ($entries['StartupWMClass'] -ne $AppId) { throw "desktop StartupWMClass is $($entries['StartupWMClass']), expected $AppId" }
}

# Desktop entry.
$DesktopDir = Join-Path $DataDir 'usr/share/applications'
New-Item -ItemType Directory -Path $DesktopDir -Force | Out-Null
$DesktopSource = Join-Path $PSScriptRoot "$AppId.desktop"
Assert-DesktopEntry -Path $DesktopSource
Copy-Item -LiteralPath $DesktopSource -Destination (Join-Path $DesktopDir "$AppId.desktop") -Force

# AppStream metadata, with the version from Cargo.toml.
$MetainfoPath = Join-Path $DataDir "usr/share/metainfo/$AppId.metainfo.xml"
$Metainfo = (Get-Content -LiteralPath (Join-Path $PSScriptRoot "$AppId.metainfo.xml") -Raw).Replace('@VERSION@', $Version).Replace('@RELEASE_DATE@', $ReleaseDate)
[xml]$Metainfo | Out-Null  # Throws if the XML is not well formed.
Write-TextFile -Path $MetainfoPath -Text $Metainfo

# Hicolor icons (PNG) and the scalable SVG. Each PNG must be square and
# match the size of its hicolor directory.
Add-Type -AssemblyName System.Drawing
$Hicolor = Join-Path $PSScriptRoot 'icons/hicolor'
Get-ChildItem -LiteralPath $Hicolor -Directory | ForEach-Object {
    $sizeDir = $_.Name
    $expected = [int]($sizeDir.Split('x')[0])
    $png = Join-Path $_.FullName "apps/$AppName.png"
    if (Test-Path -LiteralPath $png) {
        $image = [System.Drawing.Image]::FromFile($png)
        try {
            if ($image.Width -ne $expected -or $image.Height -ne $expected) {
                throw "$png is $($image.Width)x$($image.Height), expected $($expected)x$($expected)"
            }
        } finally {
            $image.Dispose()
        }
        $destDir = Join-Path $DataDir "usr/share/icons/hicolor/$sizeDir/apps"
        New-Item -ItemType Directory -Path $destDir -Force | Out-Null
        Copy-Item -LiteralPath $png -Destination (Join-Path $destDir "$AppName.png") -Force
    }
}
$ScalableDir = Join-Path $DataDir 'usr/share/icons/hicolor/scalable/apps'
New-Item -ItemType Directory -Path $ScalableDir -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "icons/$AppName.svg") -Destination $ScalableDir

# Deliberately no usr/bin: the payload is metadata plus this note.
Write-TextFile -Path (Join-Path $DataDir "usr/share/doc/$TestPackage/TEST-PAYLOAD.txt") -Text @"
Capturador Debian package structure test
========================================

This is a STRUCTURE TEST payload, not an installable Capturador package.
There is no executable in usr/bin on purpose: shipping a non-Linux binary
pretending to be Capturador would be worse than shipping nothing.

The real .deb is built on Linux by packaging/linux/build-deb.sh, which
compiles target/release/capturador and installs it as usr/bin/capturador.

Package: $TestPackage
Version: $Version
"@

# md5sums, as Debian expects them (paths relative to /, two spaces).
$DataFiles = @(Get-ChildItem -LiteralPath $DataDir -Recurse -File)
$Md5Lines = foreach ($file in $DataFiles) {
    $relative = $file.FullName.Substring($DataDir.Length + 1).Replace('\', '/')
    $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm MD5).Hash.ToLowerInvariant()
    "$hash  $relative"
}
Write-TextFile -Path (Join-Path $ControlDir 'md5sums') -Text (($Md5Lines | Sort-Object) -join $LF)

# control.
$InstalledSize = [int][math]::Ceiling((($DataFiles | Measure-Object -Property Length -Sum).Sum) / 1024)
$Control = @"
Package: $TestPackage
Version: $Version
Architecture: all
Maintainer: $Maintainer
Installed-Size: $InstalledSize
Section: graphics
Priority: optional
Description: structural test payload for the Capturador Linux packaging
 This package contains only desktop metadata, icons and a README. It has no
 executable and is not meant to be installed. The real .deb is built on
 Linux by build-deb.sh, which compiles the release binary.
"@
Write-TextFile -Path (Join-Path $ControlDir 'control') -Text $Control

# Tar the two members, then write the ar container.
$ControlTar = Join-Path $StageRoot 'control.tar.gz'
$DataTar = Join-Path $StageRoot 'data.tar.gz'
New-TarGz -SourceDir $ControlDir -Destination $ControlTar
New-TarGz -SourceDir $DataDir -Destination $DataTar

$DebPath = Join-Path $OutputDir ("{0}_{1}_all.deb" -f $TestPackage, $Version)
if (Test-Path -LiteralPath $DebPath) { Remove-Item -LiteralPath $DebPath -Force }
$DebianBinary = Join-Path $StageRoot 'debian-binary'
Write-TextFile -Path $DebianBinary -Text ('2.0' + $LF)
Write-ArArchive -Path $DebPath -Members @($DebianBinary, $ControlTar, $DataTar)

# ---------------------------------------------------------------------------
# Validate by reading the archive back, exactly as dpkg would.
# ---------------------------------------------------------------------------
$Members = Read-ArArchive -Path $DebPath
$Expected = @('debian-binary', 'control.tar.gz', 'data.tar.gz')
foreach ($name in $Expected) {
    if (-not $Members.Contains($name)) { throw "missing ar member: $name" }
}
if ($Members.Keys.Count -ne 3) { throw "unexpected ar members: $($Members.Keys -join ', ')" }
$DebianBinaryText = [System.Text.Encoding]::ASCII.GetString($Members['debian-binary'])
if ($DebianBinaryText -ne ('2.0' + $LF)) { throw "bad debian-binary: $($DebianBinaryText.Replace($LF, '\n'))" }

$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ('capturador-deb-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $Tmp | Out-Null
try {
    $ControlTarTmp = Join-Path $Tmp 'control.tar.gz'
    $DataTarTmp = Join-Path $Tmp 'data.tar.gz'
    [System.IO.File]::WriteAllBytes($ControlTarTmp, $Members['control.tar.gz'])
    [System.IO.File]::WriteAllBytes($DataTarTmp, $Members['data.tar.gz'])

    $ControlNames = @(& tar -tzf $ControlTarTmp | ForEach-Object { ($_ -replace '^\./', '').TrimEnd('/') })
    $DataNames = @(& tar -tzf $DataTarTmp | ForEach-Object { ($_ -replace '^\./', '').TrimEnd('/') })
    if ($ControlNames -notcontains 'control') { throw 'control.tar.gz has no control member' }
    if ($ControlNames -notcontains 'md5sums') { throw 'control.tar.gz has no md5sums member' }
    if ($DataNames -contains 'usr/bin/capturador') { throw 'test payload must not ship usr/bin/capturador' }
    if (-not ($DataNames -contains "usr/share/applications/$AppId.desktop")) { throw 'desktop entry missing from data.tar.gz' }
    if (-not ($DataNames -contains "usr/share/metainfo/$AppId.metainfo.xml")) { throw 'AppStream metadata missing from data.tar.gz' }
    if (-not ($DataNames -contains 'usr/share/icons/hicolor/scalable/apps/capturador.svg')) { throw 'scalable icon missing from data.tar.gz' }
    $DataNames = @($DataNames | Where-Object { $_ -ne '' })

    & tar -xzf $ControlTarTmp -C $Tmp ./control 2>$null
    if ($LASTEXITCODE -ne 0) { & tar -xzf $ControlTarTmp -C $Tmp control }
    if ($LASTEXITCODE -ne 0) { throw 'tar could not extract control' }
    $ControlText = Get-Content -LiteralPath (Join-Path $Tmp 'control') -Raw
} finally {
    Remove-Item -LiteralPath $Tmp -Recurse -Force -ErrorAction SilentlyContinue
}

$Hash = (Get-FileHash -LiteralPath $DebPath -Algorithm SHA256).Hash
$DebLength = (Get-Item -LiteralPath $DebPath).Length

if (-not $KeepStage) {
    Remove-Item -LiteralPath $StageRoot -Recurse -Force
}

Write-Host ''
Write-Host '=== STRUCTURE TEST ONLY: no executable payload ==='
Write-Host 'The installable package is built on Linux by packaging/linux/build-deb.sh.'
Write-Host ''
Write-Host "Debian package (structure test): $DebPath"
Write-Host "  bytes:   $DebLength"
Write-Host "  sha256:  $Hash"
Write-Host "  members: $($Members.Keys -join ', ')"
Write-Host ''
Write-Host 'control:'
Write-Host $ControlText.TrimEnd()
Write-Host ''
Write-Host 'data.tar.gz:'
$DataNames | ForEach-Object { Write-Host "  $_" }
Write-Host ''
Write-Host 'Validation: ar members, debian-binary, control, md5sums and data paths OK.'
