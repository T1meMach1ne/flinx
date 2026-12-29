<#
.SYNOPSIS
    Flinx Windows Release Builder (Dual Artifact: Offline NSIS Setup EXE + Portable ZIP)
    Uses domestic GitHub mirror once to cache NSIS 3.13 locally, then compiles MUI2 installer completely offline.
#>
param(
    [string]$MirrorPrefix = "https://gh-proxy.com/",
    [switch]$SkipBuild,
    [switch]$SkipNsis
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

$Pkg = Get-Content (Join-Path $RepoRoot "package.json") -Raw | ConvertFrom-Json
$Version = $Pkg.version
Write-Host "=== Building Flinx v$Version ===" -ForegroundColor Cyan

# 1. Stop any running flinx.exe so linker doesn't hit Windows os error 5 lock
Get-Process -Name flinx -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 600

# 2. Build clean production flinx.exe via Tauri CLI (--no-bundle embeds dist via custom-protocol)
if (-not $SkipBuild) {
    Write-Host "Running pnpm tauri build --no-bundle ..." -ForegroundColor Cyan
    pnpm tauri build --no-bundle
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

$ExePath = Join-Path $RepoRoot "target\release\flinx.exe"
if (-not (Test-Path $ExePath)) {
    throw "Missing built binary: $ExePath"
}

# 3. Package Portable ZIP
$StageDir = Join-Path $env:TEMP "flinx-v$Version-stage"
if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Path $StageDir | Out-Null
Copy-Item $ExePath (Join-Path $StageDir "flinx.exe")
Copy-Item (Join-Path $RepoRoot "README.md") (Join-Path $StageDir "README.md")
Copy-Item (Join-Path $RepoRoot "CHANGELOG.md") (Join-Path $StageDir "CHANGELOG.md")
New-Item -ItemType File -Path (Join-Path $StageDir "portable") | Out-Null

$ZipPath = Join-Path $RepoRoot "target\release\Flinx-v$Version-windows-portable.zip"
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -CompressionLevel Optimal
Remove-Item -Recurse -Force $StageDir -ErrorAction SilentlyContinue

# 4. Build Standard Windows NSIS Installer completely offline (auto-caches NSIS via domestic mirror once)
$NsisOutFile = $null
if (-not $SkipNsis) {
    $NsisDir = Join-Path $env:LOCALAPPDATA "tauri\NSIS"
    $MakeNsis = Join-Path $NsisDir "makensis.exe"
    if (-not (Test-Path $MakeNsis)) {
        $sysNsis = "C:\Program Files (x86)\NSIS\makensis.exe"
        if (Test-Path $sysNsis) {
            $MakeNsis = $sysNsis
        } else {
            Write-Host "Caching NSIS 3.13 via mirror into $NsisDir ..."
            New-Item -ItemType Directory -Path $NsisDir -Force | Out-Null
            $tmpNsis = Join-Path $env:TEMP "flinx-nsis-3.13.zip"
            Invoke-WebRequest -Uri "${MirrorPrefix}https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip" -OutFile $tmpNsis -TimeoutSec 60 -UseBasicParsing
            $tmpExt = Join-Path $env:TEMP "flinx-nsis-ext"
            if (Test-Path $tmpExt) { Remove-Item -Recurse -Force $tmpExt }
            Expand-Archive -Path $tmpNsis -DestinationPath $tmpExt -Force
            $inner = Get-ChildItem -Path $tmpExt -Directory | Select-Object -First 1
            if ($inner -and (Test-Path (Join-Path $inner.FullName "makensis.exe"))) {
                Copy-Item -Path (Join-Path $inner.FullName "*") -Destination $NsisDir -Recurse -Force
            } else {
                Copy-Item -Path (Join-Path $tmpExt "*") -Destination $NsisDir -Recurse -Force
            }
            Remove-Item -Recurse -Force $tmpNsis, $tmpExt -ErrorAction SilentlyContinue
        }
    }

    if (Test-Path $MakeNsis) {
        $BundleDir = Join-Path $RepoRoot "target\release\bundle\nsis"
        New-Item -ItemType Directory -Path $BundleDir -Force | Out-Null
        $NsisOutFile = Join-Path $BundleDir "Flinx-v$Version-x64-setup.exe"
        $NsiScript = Join-Path $RepoRoot "scripts\flinx-installer.nsi"
        Write-Host "Compiling offline NSIS installer: $NsisOutFile ..." -ForegroundColor Cyan
        & $MakeNsis /INPUTCHARSET UTF8 "/DPRODUCT_VERSION=$Version" "/DEXE_SOURCE=$ExePath" "/DOUT_FILE=$NsisOutFile" $NsiScript
        if ($LASTEXITCODE -ne 0) {
            throw "makensis failed with exit code $LASTEXITCODE"
        }
    }
}

Write-Host "=== Release Artifacts Ready ===" -ForegroundColor Green
Write-Host "Portable EXE: $ExePath ($([math]::Round((Get-Item $ExePath).Length / 1MB, 2)) MB)"
Write-Host "Portable ZIP: $ZipPath ($([math]::Round((Get-Item $ZipPath).Length / 1MB, 2)) MB)"
if ($NsisOutFile -and (Test-Path $NsisOutFile)) {
    Write-Host "NSIS Setup:   $NsisOutFile ($([math]::Round((Get-Item $NsisOutFile).Length / 1MB, 2)) MB)"
}
