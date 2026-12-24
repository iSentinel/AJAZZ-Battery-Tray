<#
.SYNOPSIS
    End-to-end test of the Windows updater: upgrade from an older build to
    a newer one and roll back when the new version fails to start or crashes.

.DESCRIPTION
    Runs on a Windows CI machine (needs administrator rights for the setup
    part). Nothing is downloaded or published. Seven parts:

    Portable  The old EXE installs the new one through the same code the
              tray uses (--self-test-portable-update): it starts the update
              helper and quits; the helper replaces the EXE. Checks that the
              new version keeps running, reports the new version and that
              the backup is deleted only after its start was confirmed.
    Rollback  Same, but the new copy is told to fail before it confirms its
              start (AJAZZ_TEST_FAIL_AFTER_UPDATE=1). Checks that the old EXE
              is back, the failed file is kept as .failed and the old
              version runs again.
    Crash     Same, but the new copy is killed before it confirms its
              start. Checks that the helper puts the old version back and
              runs it.
    Power     The helper and the new copy are both killed after the
              replacement, like a power loss. Checks that the next normal
              start puts the old version back and runs it.
    Invalid   The new file is a damaged program Windows cannot start. Checks that
              the helper puts the old version back and runs it.
    Copy      The state after a power loss while the new file was written
              (half-written .new file and marker). Checks that the next
              start keeps the old version and removes the leftovers.
    Setup     Installs the old setup, then runs the new setup with the
              tray's update command line (/relaunch=1) while the tray quits,
              like a real update. Checks the new version keeps running from
              Program Files, then that a setup blocked by the running tray
              fails and leaves the installed version working. Uninstalls.

.PARAMETER OldExe
    Older portable EXE, a test build (dotnet publish -p:UpdateSelfTest=true
    with a lower -p:Version). Release builds lack the test commands.
.PARAMETER NewExe
    Newer portable EXE, also a test build (-p:UpdateSelfTest=true).
.PARAMETER OldSetup
    Setup built from OldExe. Omit together with NewSetup to skip the setup part.
.PARAMETER NewSetup
    Setup built from NewExe.
.PARAMETER SetupStep
    Run only one step of the setup part: Upgrade, Blocked or Uninstall, in
    this order; each needs the one before. Needs OldSetup and NewSetup. CI
    runs them one by one: when a machine is lost, its log is lost too, and
    only the name of the running step tells where it happened.

.EXAMPLE
    ./tools/Test-WindowsUpdate.ps1 -OldExe dist/old/AJAZZBatteryTray.exe `
        -NewExe dist/test-new/AJAZZBatteryTray.exe `
        -OldSetup dist/installer/old-setup.exe `
        -NewSetup dist/installer/AJAZZBatteryTray-Setup-win-x64.exe
#>
param(
    [Parameter(Mandatory)] [string] $OldExe,
    [Parameter(Mandatory)] [string] $NewExe,
    [string] $OldSetup,
    [string] $NewSetup,
    [ValidateSet('Upgrade', 'Blocked', 'Uninstall')] [string] $SetupStep
)
$ErrorActionPreference = 'Stop'
if ($SetupStep -and -not ($OldSetup -and $NewSetup)) {
    throw '-SetupStep needs -OldSetup and -NewSetup'
}
$Name = 'AJAZZBatteryTray'
$Installed = Join-Path $env:ProgramFiles "AJAZZ Battery Tray\$Name.exe"
$Silent = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-')
# The helper replaces the EXE once the old copy has closed, and the new copy
# confirms its start after 10 more seconds; wait a little longer.
$ConfirmWaitSeconds = 25

function Get-ProductVersion([string] $Path) {
    # "0.3.0-beta.60+commit" -> "0.3.0-beta.60"
    ((Get-Item -LiteralPath $Path).VersionInfo.ProductVersion -split '\+')[0]
}

function Get-TrayProcesses([string] $Path) {
    @(Get-Process $Name -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Path })
}

function Stop-UpdateHelpers {
    # Helper copies run from the temporary folder as AJAZZBatteryTray-update-helper-<id>.
    Get-Process "$Name-update-helper-*" -ErrorAction SilentlyContinue | Stop-Process -Force
}

function Stop-AllTrays {
    Stop-UpdateHelpers
    Get-Process $Name -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 1
}

function Wait-Until([scriptblock] $Condition, [int] $Seconds) {
    # Check the condition every quarter second until it is true or time is up.
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 250
    }
}

function Wait-ForNewVersion([string] $Exe) {
    # Wait until the helper has put the new EXE in place and started it.
    $newVersion = Get-ProductVersion $NewExe
    for ($i = 0; $i -lt 60; $i++) {
        if ((Get-ProductVersion $Exe) -eq $newVersion -and (Get-TrayProcesses $Exe).Count -eq 1) { return }
        Start-Sleep -Milliseconds 250
    }
    throw "FAIL: new version did not start from $Exe"
}

function Assert-True([bool] $Condition, [string] $Message) {
    if (-not $Condition) {
        Show-CrashDetails
        throw "FAIL: $Message"
    }
    Write-Host "PASS: $Message"
}

function Invoke-Program([string] $Path, [string[]] $Arguments) {
    # WaitForExit waits for this process only, not for programs it starts.
    $process = Start-Process -FilePath $Path -ArgumentList $Arguments -PassThru
    # Keep the process handle open now; otherwise PowerShell may lose the
    # exit code of a program that finishes very quickly.
    $null = $process.Handle
    if (-not $process.WaitForExit(300000)) { throw "$Path did not finish in 5 minutes" }
    if ($process.ExitCode -ne 0) { Show-CrashDetails }
    $process.ExitCode
}

function Show-CrashDetails {
    # A .NET program that crashes writes the error to the Windows event log.
    Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = '.NET Runtime' } `
        -MaxEvents 2 -ErrorAction SilentlyContinue |
        ForEach-Object { Write-Host $_.Message }
    # Errors the tray caught itself are written to its own log file.
    $log = Join-Path $env:APPDATA "$Name\app.log"
    if (Test-Path $log) { Get-Content -LiteralPath $log -Tail 20 | Write-Host }
}

function New-PortableFolder {
    $dir = Join-Path $env:RUNNER_TEMP ('ajazz-update-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $dir | Out-Null
    Copy-Item $OldExe (Join-Path $dir "$Name.exe")
    Copy-Item $NewExe (Join-Path $dir 'new-version.exe')
    $dir
}

function Test-PortableUpgrade {
    $dir = New-PortableFolder
    $exe = Join-Path $dir "$Name.exe"
    $code = Invoke-Program $exe @('--self-test-portable-update', (Join-Path $dir 'new-version.exe'))
    Assert-True ($code -eq 0) "old portable copy applied the update (exit code: $code)"
    Start-Sleep -Seconds $ConfirmWaitSeconds
    Assert-True ((Get-TrayProcesses $exe).Count -eq 1) 'new portable version keeps running'
    Assert-True ((Get-ProductVersion $exe) -eq (Get-ProductVersion $NewExe)) 'portable EXE has the new version'
    Assert-True (-not (Test-Path "$exe.old")) 'backup deleted after confirmed start'
    Assert-True (-not (Test-Path "$exe.new")) 'no staged file left after the update'
    Stop-AllTrays
}

function Test-PortableRollback {
    $dir = New-PortableFolder
    $exe = Join-Path $dir "$Name.exe"
    $env:AJAZZ_TEST_FAIL_AFTER_UPDATE = '1'
    try {
        $code = Invoke-Program $exe @('--self-test-portable-update', (Join-Path $dir 'new-version.exe'))
    } finally {
        Remove-Item Env:AJAZZ_TEST_FAIL_AFTER_UPDATE
    }
    Assert-True ($code -eq 0) "old portable copy applied the failing update (exit code: $code)"
    Start-Sleep -Seconds $ConfirmWaitSeconds
    Assert-True ((Get-ProductVersion $exe) -eq (Get-ProductVersion $OldExe)) 'old EXE restored after failed start'
    Assert-True ((Get-ProductVersion "$exe.failed") -eq (Get-ProductVersion $NewExe)) 'failed new EXE kept as .failed'
    Assert-True (-not (Test-Path "$exe.old")) 'no backup left after rollback'
    Assert-True ((Get-TrayProcesses $exe).Count -eq 1) 'old version runs again'
    Stop-AllTrays
}

function Test-PortableCrashRecovery {
    $dir = New-PortableFolder
    $exe = Join-Path $dir "$Name.exe"
    $code = Invoke-Program $exe @('--self-test-portable-update', (Join-Path $dir 'new-version.exe'))
    Assert-True ($code -eq 0) "old portable copy applied the update before a crash (exit code: $code)"
    # Kill the new copy abruptly before it confirms its start (10 s);
    # the helper is still watching and must put the old version back.
    Wait-ForNewVersion $exe
    Get-TrayProcesses $exe | Stop-Process -Force
    Start-Sleep -Seconds 5
    Assert-True ((Get-ProductVersion $exe) -eq (Get-ProductVersion $OldExe)) 'old EXE restored after a crash'
    Assert-True ((Get-ProductVersion "$exe.failed") -eq (Get-ProductVersion $NewExe)) 'crashed new EXE kept as .failed'
    Assert-True (-not (Test-Path "$exe.pending")) 'crash marker removed after rollback'
    Assert-True ((Get-TrayProcesses $exe).Count -eq 1) 'old version runs again after a crash'
    Stop-AllTrays
}

function Test-PortablePowerLoss {
    $dir = New-PortableFolder
    $exe = Join-Path $dir "$Name.exe"
    $code = Invoke-Program $exe @('--self-test-portable-update', (Join-Path $dir 'new-version.exe'))
    Assert-True ($code -eq 0) "old portable copy applied the update before a power loss (exit code: $code)"
    # Like a power loss: the helper and the new copy both stop at once,
    # after the replacement and before the start was confirmed.
    Wait-ForNewVersion $exe
    Stop-UpdateHelpers
    Get-TrayProcesses $exe | Stop-Process -Force
    Start-Sleep -Seconds 1
    Assert-True ((Test-Path "$exe.pending") -and (Test-Path "$exe.old")) 'marker and backup still there after the power loss'
    # The next normal start notices the unconfirmed update and goes back.
    Start-Process -FilePath $exe | Out-Null
    Start-Sleep -Seconds $ConfirmWaitSeconds
    Assert-True ((Get-ProductVersion $exe) -eq (Get-ProductVersion $OldExe)) 'old EXE restored at the next start'
    Assert-True ((Get-ProductVersion "$exe.failed") -eq (Get-ProductVersion $NewExe)) 'unconfirmed new EXE kept as .failed'
    Assert-True (-not (Test-Path "$exe.pending")) 'marker removed after rollback at the next start'
    Assert-True ((Get-TrayProcesses $exe).Count -eq 1) 'old version runs after the power loss'
    Stop-AllTrays
}

function Test-PortableInvalidProgram {
    # The new file is a damaged program: it starts with the program mark
    # "MZ" but has no valid program header, so Windows refuses to start it.
    # The helper must put the old version back.
    $dir = New-PortableFolder
    $exe = Join-Path $dir "$Name.exe"
    $garbage = Join-Path $dir 'new-version.exe'
    $bytes = New-Object byte[] 65536
    $bytes[0] = 0x4D
    $bytes[1] = 0x5A
    [IO.File]::WriteAllBytes($garbage, $bytes)
    $code = Invoke-Program $exe @('--self-test-portable-update', $garbage)
    Assert-True ($code -eq 0) "old portable copy handed over a file that is not a program (exit code: $code)"
    $oldVersion = Get-ProductVersion $OldExe
    Wait-Until { (Test-Path "$exe.failed") -and (Get-ProductVersion $exe) -eq $oldVersion -and
        (Get-TrayProcesses $exe).Count -eq 1 } 60
    Assert-True ((Get-ProductVersion $exe) -eq (Get-ProductVersion $OldExe)) 'old EXE restored when the new file cannot start'
    Assert-True (Test-Path "$exe.failed") 'file that cannot start kept as .failed'
    Assert-True (-not (Test-Path "$exe.pending")) 'marker removed after that rollback'
    Assert-True ((Get-TrayProcesses $exe).Count -eq 1) 'old version runs after a file that cannot start'
    Stop-AllTrays
}

function Test-PortableInterruptedCopy {
    # State after a power loss while the new file was being written next to
    # the EXE: a half-written .new file and the update marker.
    $dir = New-PortableFolder
    $exe = Join-Path $dir "$Name.exe"
    $bytes = [IO.File]::ReadAllBytes($NewExe)
    [IO.File]::WriteAllBytes("$exe.new", $bytes[0..1048575])
    New-Item -ItemType File -Path "$exe.pending" | Out-Null
    Start-Process -FilePath $exe | Out-Null
    Start-Sleep -Seconds $ConfirmWaitSeconds
    Assert-True ((Get-ProductVersion $exe) -eq (Get-ProductVersion $OldExe)) 'old EXE untouched after an interrupted copy'
    Assert-True (-not (Test-Path "$exe.new")) 'half-written file removed at the next start'
    Assert-True (-not (Test-Path "$exe.pending")) 'marker without backup removed at the next start'
    Assert-True ((Get-TrayProcesses $exe).Count -eq 1) 'old version runs after an interrupted copy'
    Stop-AllTrays
}

function Test-SetupUpgrade {
    Assert-True ((Invoke-Program $OldSetup $Silent) -eq 0) 'old setup installed'
    Assert-True ((Get-ProductVersion $Installed) -eq (Get-ProductVersion $OldExe)) 'old version in Program Files'
    Start-Process $Installed | Out-Null
    Start-Sleep -Seconds 3
    # Same command line as the tray; the tray quits right after starting setup.
    $setup = Start-Process $NewSetup -ArgumentList ($Silent + @('/CLOSEAPPLICATIONS', '/relaunch=1')) -PassThru
    Get-TrayProcesses $Installed | Stop-Process -Force
    if (-not $setup.WaitForExit(300000)) { throw 'New setup did not finish' }
    Assert-True ($setup.ExitCode -eq 0) 'new setup upgraded the old version'
    Start-Sleep -Seconds $ConfirmWaitSeconds
    Assert-True ((Get-TrayProcesses $Installed).Count -eq 1) 'upgraded tray started again and keeps running'
    Assert-True ((Get-ProductVersion $Installed) -eq (Get-ProductVersion $NewExe)) 'Program Files has the new version'
    Stop-AllTrays
}

function Test-SetupUninstall {
    $uninstaller = Join-Path $env:ProgramFiles 'AJAZZ Battery Tray\unins000.exe'
    Assert-True ((Invoke-Program $uninstaller @('/VERYSILENT', '/SUPPRESSMSGBOXES')) -eq 0) 'uninstall succeeded'
    Assert-True (-not (Test-Path $Installed)) 'program removed by uninstall'
}

function Test-SetupBlocked {
    # The running tray keeps its EXE locked; setup must give up and roll back.
    Start-Process $Installed | Out-Null
    Start-Sleep -Seconds 3
    $code = Invoke-Program $OldSetup ($Silent + @('/NOCLOSEAPPLICATIONS', '/relaunch=1'))
    Assert-True ($code -ne 0) "blocked setup reports failure (exit $code)"
    Assert-True ((Get-ProductVersion $Installed) -eq (Get-ProductVersion $NewExe)) 'installed version unchanged after failed setup'
    Assert-True ((Get-TrayProcesses $Installed).Count -eq 1) 'installed tray still running after failed setup'
    Stop-AllTrays
}

Stop-AllTrays
if (-not $SetupStep) {
    Test-PortableUpgrade
    Test-PortableRollback
    Test-PortableCrashRecovery
    Test-PortablePowerLoss
    Test-PortableInvalidProgram
    Test-PortableInterruptedCopy
}
if ($OldSetup -and $NewSetup) {
    if ($SetupStep -in '', 'Upgrade') { Test-SetupUpgrade }
    if ($SetupStep -in '', 'Blocked') { Test-SetupBlocked }
    if ($SetupStep -in '', 'Uninstall') { Test-SetupUninstall }
}
Write-Host 'PASS: Windows update end-to-end tests'
