#Requires -Version 5.1
<#
.SYNOPSIS
    Checks and builds Arke on Windows 11 (24H2) and Windows 11 LTSC 2024, x64.

.DESCRIPTION
    Runs, in order: the toolchain checks, `cargo fmt --check`, `cargo clippy -D warnings`, the
    tests, and a release build for x86_64-pc-windows-msvc. It stops at the first failure and
    returns that step's exit code. It changes nothing outside `target/` and `dist/`, so it can run
    again and again.

    The toolchain is the one `rust-toolchain.toml` pins (1.100.0), so a newer stable release
    cannot change the result.

.PARAMETER SkipTests
    Skip the test step (a quick build check).

.PARAMETER SkipClippy
    Skip clippy (not recommended: CI runs it with -D warnings).

.PARAMETER Installer
    Also build the installer with Inno Setup, into `dist\`. Needs Inno Setup 6.7.4 or later.

.PARAMETER Target
    The Rust target. Defaults to x86_64-pc-windows-msvc.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\build.ps1

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\build.ps1 -Installer
#>
[CmdletBinding()]
param(
    [switch]$SkipTests,
    [switch]$SkipClippy,
    [switch]$Installer,
    [string]$Target = 'x86_64-pc-windows-msvc'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$toolchain = '1.100.0'

function Fail {
    param([string]$Message, [string]$Hint)
    Write-Host "error: $Message" -ForegroundColor Red
    if ($Hint) { Write-Host $Hint }
    exit 1
}

# Runs one step and stops with its exit code when it fails.
function Step {
    param([string]$Name, [scriptblock]$Body)
    Write-Host "== $Name" -ForegroundColor Cyan
    & $Body
    if ($LASTEXITCODE -ne 0) {
        Write-Host "error: $Name failed (exit code $LASTEXITCODE)" -ForegroundColor Red
        exit $LASTEXITCODE
    }
}

Push-Location $root
try {
    # ── The tools ────────────────────────────────────────────────────────────────────────────
    foreach ($tool in @('rustup', 'cargo')) {
        if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
            Fail "$tool is not on PATH." @"
Install Rust with rustup: https://rustup.rs
  winget install Rustlang.Rustup
Then open a new terminal and run this script again.
"@
        }
    }

    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (-not (Test-Path $vswhere)) {
        Fail 'The Visual Studio installer (vswhere.exe) is missing.' @"
Install Visual Studio 2022 Build Tools with the "Desktop development with C++" workload:
  https://aka.ms/vs/17/release/vs_BuildTools.exe
In the installer, tick "Desktop development with C++" (MSVC v143 and the Windows 11 SDK).
"@
    }
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (-not $vs) {
        Fail 'The MSVC C++ build tools are missing.' @"
Open the Visual Studio Installer, Modify the Build Tools, and tick "Desktop development with C++".
"@
    }
    Write-Host "MSVC build tools: $vs"

    # The pinned toolchain and target, installed only when they are missing (idempotent).
    $installed = & rustup toolchain list
    if (-not ($installed | Select-String -SimpleMatch $toolchain)) {
        Step "install Rust $toolchain" { rustup toolchain install $toolchain --profile minimal --component rustfmt --component clippy }
    }
    $targets = & rustup target list --installed --toolchain $toolchain
    if (-not ($targets | Select-String -SimpleMatch $Target)) {
        Step "add target $Target" { rustup target add $Target --toolchain $toolchain }
    }
    Write-Host "toolchain: $toolchain, target: $Target"

    # ── The checks ───────────────────────────────────────────────────────────────────────────
    Step 'cargo fmt --check' { cargo fmt --all --check }

    if (-not $SkipClippy) {
        Step 'cargo clippy' { cargo clippy --locked --workspace --all-targets -- -D warnings }
    }

    if (-not $SkipTests) {
        # The repository's runner when it is there (CI uses it); cargo test otherwise.
        & cargo nextest --version *> $null
        if ($LASTEXITCODE -eq 0) {
            Step 'cargo nextest' { cargo nextest run --locked --workspace --profile ci }
        } else {
            Write-Host 'cargo-nextest is not installed; using cargo test (cargo install cargo-nextest --locked for the CI runner).' -ForegroundColor Yellow
            Step 'cargo test' { cargo test --locked --workspace }
        }
    }

    # ── The build ────────────────────────────────────────────────────────────────────────────
    Step 'cargo build --release' { cargo build --locked --release --target $Target --workspace }
    $exe = Join-Path $root "target\$Target\release\arke.exe"
    if (-not (Test-Path $exe)) { Fail "the build finished but $exe is missing." }
    $size = [math]::Round((Get-Item $exe).Length / 1MB, 1)
    Write-Host "built $exe ($size MB)" -ForegroundColor Green

    # ── The installer (optional) ────────────────────────────────────────────────────────────
    if ($Installer) {
        # Rule: the version must have been bumped before an installer (and thus an update) ships.
        # `cargo xtask release-version stable` fails while changesets are still pending.
        Step 'version bumped' { cargo xtask release-version stable }
        # Any of: ISCC on PATH, the normal install, or a portable copy (Inno Setup's own installer
        # with /portable=1 /currentuser, which needs no administrator rights).
        $candidates = @(
            (Get-Command iscc.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue),
            $env:ISCC,
            (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
            (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
            (Join-Path $env:LOCALAPPDATA 'InnoSetup6\ISCC.exe'),
            (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
        ) | Where-Object { $_ -and (Test-Path $_) }
        $iscc = $candidates | Select-Object -First 1
        if (-not $iscc) {
            Fail 'Inno Setup 6 is not installed.' @"
Install Inno Setup 6.7.4 or later, either normally or for this user only (no administrator prompt):
  winget install JRSoftware.InnoSetup
  or: innosetup-6.7.4.exe /portable=1 /silent /currentuser
https://jrsoftware.org/isdl.php
Then run this script again with -Installer.
"@
        }
        Write-Host "Inno Setup: $iscc"
        $version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version = "(.+)"' |
            Select-Object -First 1).Matches[0].Groups[1].Value
        $dist = Join-Path $root 'dist'
        New-Item -ItemType Directory -Force -Path $dist | Out-Null
        Step 'Inno Setup' {
            & $iscc "/DAppVersion=$version" '/DArch=x64' "/DSourceExe=$exe" "/O$dist" (Join-Path $root 'installer\arke.iss')
        }
        $setup = Join-Path $dist "arke-$version-setup.exe"
        if (-not (Test-Path $setup)) { Fail "Inno Setup finished but $setup is missing." }
        Write-Host "built $setup" -ForegroundColor Green

        # Optional signing: set ARKE_SIGN_CERT to a .pfx and ARKE_SIGN_PASSWORD to its password.
        if ($env:ARKE_SIGN_CERT) {
            $signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
            if (-not $signtool) {
                Fail 'ARKE_SIGN_CERT is set but signtool.exe is not on PATH.' 'It comes with the Windows SDK (Windows Kits\10\bin\*\x64\signtool.exe).'
            }
            foreach ($file in @($exe, $setup)) {
                Step "sign $(Split-Path -Leaf $file)" {
                    & $signtool.Source sign /fd sha256 /tr http://timestamp.digicert.com /td sha256 `
                        /f $env:ARKE_SIGN_CERT /p $env:ARKE_SIGN_PASSWORD $file
                }
            }
        }
    }

    Write-Host 'all steps passed' -ForegroundColor Green
    exit 0
}
finally {
    Pop-Location
}
