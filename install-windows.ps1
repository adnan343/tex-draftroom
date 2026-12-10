# Installs the Windows editor prerequisites and runs the workstation setup.
[CmdletBinding()]
param(
    [switch]$ConfigureOnly,
    [ValidateSet('zed', 'vscode')]
    [string]$Editor,
    [string]$TexDirectory,
    [string]$TexRepository,
    [switch]$Help
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ($Help) {
    Write-Output 'Usage: install-windows.cmd [-Editor zed|vscode] [-ConfigureOnly] [-TexDirectory PATH] [-TexRepository URL_OR_PATH]'
    Write-Output 'Choose an editor in the terminal or pass -Editor to skip the menu. Unattended runs default to Zed.'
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
    if (-not $Editor) {
        $Editor = 'zed'
        if ($Host.Name -eq 'ConsoleHost' -and -not [Console]::IsInputRedirected) {
            Write-Host "Choose an editor`n  1) VS Code`n  2) Zed"
            do {
                Write-Host 'Enter 1 or 2: ' -NoNewline
                $choice = [Console]::ReadLine()
                if ($null -eq $choice) { throw 'Installation cancelled.' }
                $choice = $choice.Trim()
                if ($choice -notin @('1', '2')) {
                    Write-Host 'Please enter 1 for VS Code or 2 for Zed.'
                }
            } while ($choice -notin @('1', '2'))
            if ($choice -eq '1') { $Editor = 'vscode' }
        }
    }
    if ($Editor -eq 'vscode') {
        if (Get-Process -Name Code -ErrorAction SilentlyContinue) {
            throw 'Close VS Code before running setup.'
        }
    } elseif (Get-Process -Name Zed, SumatraPDF -ErrorAction SilentlyContinue) {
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

    $setupArgs = @('-B', "$PSScriptRoot\windows\setup_windows.py", '--editor', $Editor.ToLowerInvariant())
    if ($Editor -eq 'vscode') {
        $codeCandidates = @(
            "$env:LOCALAPPDATA\Programs\Microsoft VS Code\bin\code.cmd",
            "$env:ProgramFiles\Microsoft VS Code\bin\code.cmd"
        )
        $code = Find-Application 'code.cmd' $codeCandidates
        if (-not $code) {
            Install-WinGetPackage 'Microsoft.VisualStudioCode'
            $code = Find-Application 'code.cmd' $codeCandidates
        }
        if (-not $code) { throw 'Could not locate the VS Code CLI. Add its bin directory to Path and rerun setup.' }
        $setupArgs += @('--editor-cli', $code)
    } else {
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
        $setupArgs += @('--editor-cli', $zed, '--viewer', $sumatra)
    }
    if ($ConfigureOnly) { $setupArgs += '--configure-only' }
    if ($TexDirectory) { $setupArgs += @('--tex-directory', $TexDirectory) }
    if ($TexRepository) { $setupArgs += @('--tex-repository', $TexRepository) }
    & $python @setupArgs
    exit $LASTEXITCODE
} catch {
    Write-Error $_ -ErrorAction Continue
    exit 1
}
