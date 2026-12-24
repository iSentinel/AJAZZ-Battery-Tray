<#
.SYNOPSIS
    Checks the setup program of the Rust tray by using it.
.DESCRIPTION
    Installs the program silently into a temporary folder, checks what is
    there, and removes it again. Also checks that nothing is removed or
    replaced while the program runs, and that the start-up entry goes only
    when it belongs to the installed copy.

    Changes the start-up entry of the current user while it runs, so use it
    on a build machine, not on a computer where the program is installed.
.PARAMETER Setup
    The setup program to check.
.EXAMPLE
    ./tools/Test-Installer.ps1 -Setup target/installer/ajazz-rust-setup-windows-x64.exe
#>
param([Parameter(Mandatory)][string]$Setup)

$ErrorActionPreference = 'Stop'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$runValue = 'AJAZZBatteryTrayRust'
$folder = Join-Path ([IO.Path]::GetTempPath()) "ajazz setup $PID"
$program = Join-Path $folder 'ajazz-tray.exe'
$remover = Join-Path $folder 'unins000.exe'
$silent = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'

# Stop with a message when a check fails.
function Assert([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw "Failed: $Message" }
    Write-Host "OK: $Message"
}

# Run a program to its end and return its exit code.
function Invoke-Program([string]$File, [string[]]$Arguments) {
    (Start-Process $File -ArgumentList $Arguments -Wait -PassThru).ExitCode
}

# Install into the temporary folder and return the exit code.
function Install { Invoke-Program $Setup ($silent + "/DIR=`"$folder`"") }

# The remover copies itself and ends first, so wait until the folder is gone.
function Uninstall {
    $null = Invoke-Program $remover $silent
    for ($try = 0; $try -lt 30 -and (Test-Path $folder); $try++) { Start-Sleep 1 }
}

# The start-up command stored now, or nothing.
function Get-StartCommand {
    (Get-ItemProperty $runKey -ErrorAction SilentlyContinue).$runValue
}

# Store a start-up command.
function Set-StartCommand([string]$Command) {
    if (-not (Test-Path $runKey)) { $null = New-Item $runKey }
    Set-ItemProperty $runKey $runValue $Command
}

Assert ((Install) -eq 0) 'the program is installed'
foreach ($name in 'ajazz-tray.exe', 'README-tray.md', 'LICENSE', 'LICENSE-Inter-font.txt') {
    Assert (Test-Path (Join-Path $folder $name)) "$name is there"
}
Assert ((Install) -eq 0) 'it can be installed again over itself'

# A file open without the right to write looks like a running program.
$running = [IO.File]::Open($program, 'Open', 'Read', 'Read')
try {
    Assert ((Install) -ne 0) 'a running program is not replaced'
    $null = Invoke-Program $remover $silent
    Start-Sleep 3
    Assert (Test-Path $remover) 'a running program is not removed'
} finally { $running.Dispose() }

Set-StartCommand '"C:\other\ajazz-tray.exe"'
Uninstall
Assert (-not (Test-Path $program)) 'the program is removed'
Assert ($null -ne (Get-StartCommand)) 'the start-up entry of another copy stays'

Assert ((Install) -eq 0) 'the program is installed again'
Set-StartCommand "`"$program`""
Uninstall
Assert (-not (Test-Path $program)) 'the program is removed again'
Assert ($null -eq (Get-StartCommand)) 'its own start-up entry is removed'
