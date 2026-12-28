#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $RepoRoot

try {
    $Metadata = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
    $Pkg = $Metadata.packages | Where-Object { $_.name -eq "pastepaw-rust" } | Select-Object -First 1
    if (-not $Pkg) {
        throw "Could not find package 'pastepaw-rust' in cargo metadata."
    }
    $Version = $Pkg.version

    $IsccCmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($IsccCmd) {
        $IsccPath = $IsccCmd.Source
    } else {
        $Candidates = @(
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
            "${env:ProgramFiles}\Inno Setup 6\ISCC.exe"
        )
        $IsccPath = $Candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    }

    if (-not $IsccPath) {
        throw "Inno Setup compiler (ISCC.exe) not found. Install via: winget install JRSoftware.InnoSetup"
    }

    cargo build --release --locked
    & $IsccPath "/DAppVersion=$Version" "scripts\packaging\windows\pastepaw-rust.iss"

    $Installer = Join-Path $RepoRoot "target\installer\pastepaw-rust-$Version-windows-x64-setup.exe"
    Write-Host "Built Windows installer: $Installer"
} finally {
    Pop-Location
}
