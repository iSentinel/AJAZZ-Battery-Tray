<#
.SYNOPSIS
    Checks the setup program of the Rust tray by using it.
.DESCRIPTION
    Installs the program silently into a temporary folder, checks what is
    there, and removes it again. Also checks that nothing is removed or
    replaced while the program runs, and that the start-up entry goes only
    when it belongs to the installed copy. At the end it installs the
    program next to the regular app, in the folder both use, and checks that
    removing one leaves the other.

    Needs administrator rights and changes the installed programs and the
    start-up entry of the current user, so use it on a build machine, not on
    a computer where one of the programs is installed.
    The program itself is started in the moment between the check "is it
    running?" and the change of its files. It must refuse to run then.
.PARAMETER Setup
    The setup program to check.
.PARAMETER GapSetup
    The same setup built with /DTestGap, which waits in that moment.
.PARAMETER RegularSetup
    The setup program of the regular app. The program inside may be any file.
.EXAMPLE
    ./tools/Test-Installer.ps1 -Setup target/installer/ajazz-rust-setup-windows-x64.exe -GapSetup target/installer/test-gap-setup.exe -RegularSetup target/installer/test-regular-setup.exe
#>
param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][string]$GapSetup,
    [Parameter(Mandatory)][string]$RegularSetup
)

$ErrorActionPreference = 'Stop'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$runValue = 'AJAZZBatteryTrayRust'
$folder = Join-Path ([IO.Path]::GetTempPath()) "ajazz setup $PID"
$program = Join-Path $folder 'ajazz-tray.exe'
$remover = Join-Path $folder 'unins000.exe'
$lock = Join-Path $env:APPDATA 'ajazz-tray\running.lock'
$gap = "$folder.gap"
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
$installOptions = $silent + "/DIR=`"$folder`""
function Install { Invoke-Program $Setup $installOptions }

# Wait until a check gives true, at most 60 seconds. Returns its answer.
function Wait-Until([scriptblock]$Check) {
    for ($try = 0; $try -lt 120 -and -not (& $Check); $try++) { Start-Sleep -Milliseconds 500 }
    [bool](& $Check)
}

# Run a setup or remover that stops in the gap, start the program there,
# and let the setup go on. The program must be installed before. Returns
# the exit code of the setup or remover.
function Test-Gap([string]$File, [string[]]$Arguments, [string]$What) {
    if (-not (Test-Path $program)) { throw "Nothing to start during $What" }
    $null = New-Item $gap -ItemType File -Force
    $env:AJAZZ_SETUP_TEST_GAP = $gap
    try {
        $changing = Start-Process $File -ArgumentList $Arguments -PassThru
        # Read now, or the exit code is lost when the process ends.
        $null = $changing.Handle
        Assert (Wait-Until { Test-Path "$gap.reached" }) "$What has begun"
        $started = Start-Process $program -PassThru
        $null = $started.Handle
        $ended = $started.WaitForExit(30000)
        if (-not $ended) { $started.Kill() }
        # A program that found no place for its icon would end with 1.
        Assert ($ended -and $started.ExitCode -eq 0) "the program refuses to start during $What"
    } finally {
        Remove-Item $gap, "$gap.reached" -ErrorAction SilentlyContinue
        $env:AJAZZ_SETUP_TEST_GAP = $null
    }
    Assert ($changing.WaitForExit(60000)) "$What ends"
    $changing.ExitCode
}

# Whether nobody holds the lock file.
function Test-LockFree {
    try { [IO.File]::Open($lock, 'Open', 'ReadWrite', 'None').Dispose(); $true } catch { $false }
}

# The remover goes on in a copy of itself, so wait until the folder is gone
# and the lock is given back.
function Uninstall {
    $null = Invoke-Program $remover $silent
    $null = Wait-Until { -not (Test-Path $folder) }
    Assert (Wait-Until { Test-LockFree }) 'the lock is given back after the removal'
}

# Remove the program with this AppId, as the Windows settings do, and wait
# until its file is gone.
function Uninstall-App([string]$Id, [string]$File) {
    $key = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{$Id}_is1"
    $command = (Get-ItemProperty $key).UninstallString.Trim('"')
    $null = Invoke-Program $command $silent
    Assert (Wait-Until { -not (Test-Path $File) }) "$File is removed"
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

# The running program holds its lock file open like this.
$running = [IO.File]::Open($lock, 'OpenOrCreate', 'ReadWrite', 'ReadWrite, Delete')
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

Assert ((Install) -eq 0) 'the program is installed for the test of the gap'
$code = Test-Gap $GapSetup $installOptions 'the update'
Assert ($code -eq 0) 'the update reports success'
Assert (Test-Path $program) 'the program is there after the update'
$null = Test-Gap $remover $silent 'the removal'
Assert (Wait-Until { -not (Test-Path $program) }) 'the program is removed after the gap'

# Both programs in the folder they use without /DIR.
$shared = Join-Path $env:ProgramFiles 'AJAZZ Battery Tray'
$rustApp = 'F8E57D16-CCDC-4F96-B239-F428A9A843FC', "$shared\ajazz-tray.exe"
$regularApp = '9829045F-37F0-4AC3-ACBD-1B5E4129A179', "$shared\AJAZZBatteryTray.exe"
Assert ((Invoke-Program $RegularSetup $silent) -eq 0) 'the regular app is installed'
Assert ((Invoke-Program $Setup $silent) -eq 0) 'the program is installed next to it'
Assert ((Test-Path $rustApp[1]) -and (Test-Path $regularApp[1])) 'both are in the same folder'
Uninstall-App @rustApp
Assert (Test-Path $regularApp[1]) 'the regular app stays'
Assert (Wait-Until { Test-LockFree }) 'the lock is given back'
Assert ((Invoke-Program $Setup $silent) -eq 0) 'the program is installed next to it again'
Uninstall-App @regularApp
Assert (Test-Path $rustApp[1]) 'the program stays when the regular app is removed'
Uninstall-App @rustApp
