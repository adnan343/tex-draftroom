# Installs the Windows editor prerequisites and runs the workstation setup.
[CmdletBinding()]
param(
    [switch]$ConfigureOnly,
    [string]$TexDirectory,
    [string]$TexRepository,
    [switch]$Help
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ($Help) {
    Write-Output 'Usage: install-windows.cmd [-ConfigureOnly] [-TexDirectory PATH] [-TexRepository URL_OR_PATH]'
    Write-Output 'Installs TeX Live 2026, Zed, SumatraPDF, and two-way SyncTeX for the current user.'
    exit 0
}

function Find-Application([string]$Name, [string[]]$Locations) {
    foreach ($location in $Locations) {
        if ($location -and (Test-Path -LiteralPath $location -PathType Leaf)) {
            return $location
        }
    }
    $application = Get-Command -Name $Name -CommandType Application -ErrorAction SilentlyContinue |
        Where-Object { $_.Source -notlike '*\WindowsApps\*' } |
        Select-Object -First 1
    if ($application) {
        return $application.Source
    }
}

function Install-WinGetPackage([string]$Id) {
    if ($ConfigureOnly) {
        throw "Install $Id before running -ConfigureOnly."
    }
    $winget = Get-Command -Name winget.exe -CommandType Application -ErrorAction SilentlyContinue
    if (-not $winget) {
        throw 'WinGet is required. Install or update App Installer from Microsoft Store, then rerun this installer.'
    }
    Write-Host "Installing $Id for the current user..."
    & $winget.Source install --id $Id --exact --source winget --scope user --silent --accept-package-agreements --accept-source-agreements
    if ($LASTEXITCODE -ne 0) {
        throw "WinGet failed to install $Id (exit code $LASTEXITCODE)."
    }
}

function Test-Python($PythonPath) {
    if (-not $PythonPath) {
        return $false
    }
    & $PythonPath -c 'import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)'
    return $LASTEXITCODE -eq 0
}

try {
    if ($env:OS -ne 'Windows_NT') {
        throw 'Run the Windows installer on Windows.'
    }
    $architecture = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    if ($architecture -ne 'AMD64') {
        throw 'This release of the Windows installer targets x86-64 PCs.'
    }
    if ($ConfigureOnly -and $TexRepository) {
        throw '-TexRepository applies only to a full installation.'
    }
    if (Get-Process -Name Zed, SumatraPDF -ErrorAction SilentlyContinue) {
        throw 'Close Zed and SumatraPDF, then rerun the installer so they can load the new settings.'
    }

    $pythonCandidates = @("$env:LOCALAPPDATA\Programs\Python\Python313\python.exe")
    $python = Find-Application 'python.exe' $pythonCandidates
    if (-not (Test-Python $python)) {
        Install-WinGetPackage 'Python.Python.3.13'
        $python = Find-Application 'python.exe' $pythonCandidates
        if (-not (Test-Python $python)) {
            throw 'Could not find Python 3.11 or later after installation.'
        }
    }

    $zedCandidates = @(
        "$env:LOCALAPPDATA\Programs\Zed\bin\zed.exe",
        "$env:ProgramFiles\Zed\bin\zed.exe"
    )
    $zed = Find-Application 'zed.exe' $zedCandidates
    if (-not $zed) {
        Install-WinGetPackage 'ZedIndustries.Zed'
        $zed = Find-Application 'zed.exe' $zedCandidates
    }

    $sumatraCandidates = @(
        "$env:LOCALAPPDATA\SumatraPDF\SumatraPDF.exe",
        "$env:ProgramFiles\SumatraPDF\SumatraPDF.exe"
    )
    $sumatra = Find-Application 'SumatraPDF.exe' $sumatraCandidates
    if (-not $sumatra) {
        Install-WinGetPackage 'SumatraPDF.SumatraPDF'
        $sumatra = Find-Application 'SumatraPDF.exe' $sumatraCandidates
    }
    if (-not $zed -or -not $sumatra) {
        throw 'Could not find the native Zed CLI or SumatraPDF. Add their directories to Path and rerun the installer.'
    }

    $setupArgs = @('-B', "$PSScriptRoot\windows\setup_windows.py", '--zed', $zed, '--viewer', $sumatra)
    if ($ConfigureOnly) { $setupArgs += '--configure-only' }
    if ($TexDirectory) { $setupArgs += @('--tex-directory', $TexDirectory) }
    if ($TexRepository) { $setupArgs += @('--tex-repository', $TexRepository) }
    & $python @setupArgs
    exit $LASTEXITCODE
} catch {
    Write-Error $_ -ErrorAction Continue
    exit 1
}
