param(
    [ValidateSet('Test', 'Fake', 'Live', 'Probe', 'Bundle')]
    [string]$Action = 'Test',
    [int]$Device = -1,
    [switch]$Sample
)

$ErrorActionPreference = 'Stop'
if (-not [Runtime.InteropServices.RuntimeInformation]::IsOSPlatform(
        [Runtime.InteropServices.OSPlatform]::Windows)) {
    throw 'Run this script in PowerShell on Windows 11 x64.'
}
if ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne
    [Runtime.InteropServices.Architecture]::X64) {
    throw 'Windows x64 is required.'
}

function Run-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Program failed with exit code $LASTEXITCODE"
    }
}

$target = 'x86_64-pc-windows-msvc'
$root = Split-Path -Parent $PSScriptRoot
$targetRoot = Join-Path $root "target/$target"
$binaries = Join-Path $root 'src-tauri/binaries'
$sidecar = Join-Path $binaries "luciveho-device-$target.exe"

function Copy-Setup([string]$Name) {
    $directory = Join-Path $targetRoot 'release/bundle/nsis'
    $version = (Get-Content (Join-Path $root 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json).version
    $setups = @(Get-ChildItem $directory -Filter "Luciveho_${version}_*-setup.exe")
    if ($setups.Count -ne 1) { throw "Expected one NSIS setup for Luciveho $version." }
    $output = Join-Path $directory $Name
    Copy-Item $setups[0].FullName $output -Force
    Get-Item $output
}

Push-Location $root
try {
    switch ($Action) {
        'Test' {
            Run-Checked 'npm.cmd' @('ci')
            Run-Checked 'npm.cmd' @('run', 'check')
            Run-Checked 'npm.cmd' @('test')
            Run-Checked 'cargo' @('test', '--locked', '--target', $target, '--workspace',
                '--exclude', 'luciveho', '--features', 'luciveho-device/fake-source,luciveho-probe/fake-source')
            Run-Checked 'cargo' @('run', '--locked', '--target', $target, '-p', 'luciveho-probe',
                '--features', 'fake-source', '--', '--fake', '--sample', '--reconnect')
        }
        'Fake' {
            New-Item -ItemType Directory -Force $binaries | Out-Null
            Run-Checked 'cargo' @('build', '--locked', '--target', $target, '-p', 'luciveho-device', '--features', 'fake-source')
            Copy-Item (Join-Path $targetRoot 'debug/luciveho-device.exe') $sidecar -Force
            $env:LUCIVEHO_FIXTURES = $root
            try {
                Run-Checked 'npm.cmd' @('run', 'tauri', '--', 'dev', '--target', $target, '--features', 'test-source')
            } finally {
                Remove-Item Env:LUCIVEHO_FIXTURES -ErrorAction SilentlyContinue
            }
        }
        'Live' {
            New-Item -ItemType Directory -Force $binaries | Out-Null
            Run-Checked 'cargo' @('build', '--locked', '--target', $target, '-p', 'luciveho-device', '--no-default-features')
            Copy-Item (Join-Path $targetRoot 'debug/luciveho-device.exe') $sidecar -Force
            Run-Checked 'npm.cmd' @('run', 'tauri', '--', 'dev', '--target', $target, '--features', 'test-source', '--', '--locked')
        }
        'Probe' {
            $probe = @('run', '--locked', '--target', $target, '-p', 'luciveho-probe', '--', '--reconnect')
            if ($Device -ge 0) { $probe += @('--device', "$Device") }
            if ($Sample) { $probe += '--sample' }
            Run-Checked 'cargo' $probe
        }
        'Bundle' {
            New-Item -ItemType Directory -Force $binaries | Out-Null
            Run-Checked 'npm.cmd' @('ci')
            Run-Checked 'cargo' @('build', '--locked', '--release', '--target', $target, '-p', 'luciveho-device', '--no-default-features')
            Copy-Item (Join-Path $targetRoot 'release/luciveho-device.exe') $sidecar -Force
            Run-Checked 'npm.cmd' @('run', 'tauri', '--', 'build', '--target', $target, '--bundles', 'nsis', '--', '--locked')
            Copy-Setup 'Luciveho-Setup.exe'
            Run-Checked 'npm.cmd' @('run', 'tauri', '--', 'bundle', '--target', $target, '--bundles', 'nsis',
                '--config', (Join-Path $root 'src-tauri/tauri.offline.conf.json'))
            Copy-Setup 'Luciveho-Offline-Setup.exe'
        }
    }
} finally {
    Pop-Location
}
