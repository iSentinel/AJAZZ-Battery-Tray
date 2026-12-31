<#
.SYNOPSIS
    Checks the setup program of the Rust tray by using it.
.DESCRIPTION
    Installs the program silently into a temporary folder, checks what is
    there, and removes it again. Also checks that a running program is
    closed first, that nothing is removed or replaced when that is not
    possible, and that the start-up entry goes only
    when it belongs to the installed copy. At the end it installs the
    regular app and checks that the setup program replaces it.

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
$sender = 'iSentinel.AjazzBatteryTray.Rust'
$senderKey = "HKLM:\Software\Classes\AppUserModelId\$sender"
$shortcutName = 'AJAZZ Battery Tray (Rust experiment).lnk'
$folder = Join-Path ([IO.Path]::GetTempPath()) "ajazz setup $PID"
$program = Join-Path $folder 'ajazz-tray.exe'
$remover = Join-Path $folder 'unins000.exe'
$lock = Join-Path $env:APPDATA 'ajazz-tray\running.lock'
$request = Join-Path (Split-Path $lock) 'close.request'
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

# Do something while setup sees another account than the signed-in one, as
# after the password of another account. Setup compares both names; here
# only the domain it finds for itself is changed.
function Invoke-AsOther([scriptblock]$Action) {
    $domain = $env:USERDOMAIN
    $env:USERDOMAIN = 'another-computer'
    try { & $Action } finally { $env:USERDOMAIN = $domain }
}

# Start the remover and wait until it gave up. It goes on in a copy of itself.
function Invoke-RefusedRemoval {
    $null = Invoke-Program $remover $silent
    Start-Sleep 3
    Assert (Wait-Until { -not (Get-CimInstance Win32_Process -Filter "CommandLine LIKE '%/SECONDPHASE%'") }) 'the remover ends'
}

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

# The start-up command stored now, or nothing.
function Get-StartCommand([string]$Name = $runValue) {
    (Get-ItemProperty $runKey -ErrorAction SilentlyContinue).$Name
}

# Store a start-up command.
function Set-StartCommand([string]$Command, [string]$Name = $runValue) {
    if (-not (Test-Path $runKey)) { $null = New-Item $runKey }
    Set-ItemProperty $runKey $Name $Command
}

# The sender name stored in the Start menu shortcut of the program.
function Get-ShortcutSender {
    $menu = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs'
    $shortcut = (New-Object -ComObject Shell.Application).NameSpace($menu).ParseName($shortcutName)
    if ($shortcut) { $shortcut.ExtendedProperty('System.AppUserModel.ID') }
}

Assert ((Install) -eq 0) 'the program is installed'
# Windows itself cannot be asked: before the first notification it reports
# an error for every sender, and afterwards it accepts any made-up name.
Assert ((Get-ItemProperty $senderKey).DisplayName -eq 'AJAZZ Battery Tray') 'its sender name is registered'
Assert ((Get-ShortcutSender) -eq $sender) 'its shortcut has the sender name'
foreach ($name in 'ajazz-tray.exe', 'README-tray.md', 'LICENSE', 'LICENSE-Inter-font.txt') {
    Assert (Test-Path (Join-Path $folder $name)) "$name is there"
}
Assert ((Install) -eq 0) 'it can be installed again over itself'

# The running program is asked to close. It ends with 0 then; a program
# that Windows had to end would give 1.
$running = Start-Process $program -PassThru
$null = $running.Handle
# Look at the lock only once the program has it: a look takes the lock for a
# moment, and a program that starts just then ends as a second copy.
Start-Sleep 5
Assert (-not $running.HasExited -and -not (Test-LockFree)) 'the program runs'
Invoke-AsOther {
    Assert ((Install) -ne 0) 'a running program is not replaced for another account'
    Invoke-RefusedRemoval
    Assert (Test-Path $remover) 'a running program is not removed for another account'
}
Assert (-not $running.HasExited -and -not (Test-Path $request)) 'the program of the other account still runs'
Assert ((Install) -eq 0) 'a running program is replaced'
Assert ($running.WaitForExit(1000) -and $running.ExitCode -eq 0) 'the program closed by itself before'
Assert (-not (Test-Path $request)) 'no request to close is left'

Invoke-AsOther { Assert ((Install) -eq 0) 'a program that does not run is replaced for any account' }

# A program that is just starting removes a request as an old one, so setup
# must ask again. Here the test holds the lock and removes the request.
$running = [IO.File]::Open($lock, 'OpenOrCreate', 'ReadWrite', 'ReadWrite, Delete')
$changing = Start-Process $Setup -ArgumentList $installOptions -PassThru
$null = $changing.Handle
try {
    foreach ($time in 'once', 'again') {
        Assert (Wait-Until { Test-Path $request }) "the program is asked $time"
        Remove-Item $request
    }
} finally { $running.Dispose() }
Assert ($changing.WaitForExit(60000) -and $changing.ExitCode -eq 0) 'setup goes on after the program closed'

# Start a stand-in that runs until it is ended, under the given name.
$standIn = Join-Path $PSScriptRoot '..\target\release\ajazz.exe'
function Start-StandIn([string]$File, [switch]$Installed) {
    if (-not $Installed) {
        $null = New-Item -ItemType Directory -Force (Split-Path $File)
        Copy-Item $standIn $File
    }
    $started = Start-Process $File 'watch' -PassThru
    $null = $started.Handle
    Start-Sleep 1
    if ($started.HasExited) { throw "$File ended by itself" }
    $started
}

# Programs of the same names in another folder must survive everything.
$elsewhere = "$folder elsewhere"
$others = 'ajazz-tray.exe', 'AJAZZBatteryTray.exe' | ForEach-Object { Start-StandIn (Join-Path $elsewhere $_) }

# A program that does not know the request is ended.
$running = Start-StandIn $program
Assert ((Install) -eq 0) 'a program that does not answer is replaced'
Assert ($running.WaitForExit(1000) -and $running.ExitCode -ne 0) 'the program was ended'

# A copy that setup cannot close holds the lock file open like this.
$running = [IO.File]::Open($lock, 'OpenOrCreate', 'ReadWrite', 'ReadWrite, Delete')
try {
    Assert ((Install) -ne 0) 'a program that cannot be closed is not replaced'
    Invoke-RefusedRemoval
    Assert (Test-Path $remover) 'a program that cannot be closed is not removed'
} finally { $running.Dispose() }

Set-StartCommand '"C:\other\ajazz-tray.exe"'
Uninstall
Assert (-not (Test-Path $program)) 'the program is removed'
Assert (-not (Test-Path $senderKey)) 'its sender name is removed'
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

# The regular app is replaced, in the folder both use without /DIR.
$folder = Join-Path $env:ProgramFiles 'AJAZZ Battery Tray'
$program = Join-Path $folder 'ajazz-tray.exe'
$regular = Join-Path $folder 'AJAZZBatteryTray.exe'
$regularKey = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{9829045F-37F0-4AC3-ACBD-1B5E4129A179}_is1'
Assert ((Invoke-Program $RegularSetup $silent) -eq 0) 'the regular app is installed'
Set-StartCommand "`"$regular`"" 'AJAZZBatteryTray'

# Whether only the regular app is there, and still starts with Windows.
function Test-Untouched {
    (Test-Path $regular) -and -not (Test-Path $program) -and
        (Get-StartCommand 'AJAZZBatteryTray') -eq "`"$regular`""
}

Invoke-AsOther { Assert ((Invoke-Program $Setup $silent) -ne 0) 'nothing is replaced for another account' }
Assert (Test-Untouched) 'nothing has changed for another account'

# Setup waits in the gap: the regular app must not start any more.
$null = New-Item $gap -ItemType File -Force
$env:AJAZZ_SETUP_TEST_GAP = $gap
try {
    $changing = Start-Process $GapSetup -ArgumentList $silent -PassThru
    $null = $changing.Handle
    Assert (Wait-Until { Test-Path "$gap.reached" }) 'the replacement has begun'
    $refused = $false
    try { (Start-Process $regular 'watch' -PassThru).Kill() } catch { $refused = $true }
    Assert $refused 'the regular app cannot start during the replacement'
    # An uninstaller that fails: the stand-in does not know its options.
    $uninstaller = Join-Path $folder 'unins000.exe'
    Move-Item $uninstaller "$uninstaller.kept"
    Copy-Item (Join-Path $PSScriptRoot '..\target\release\ajazz.exe') $uninstaller
} finally {
    Remove-Item $gap, "$gap.reached" -ErrorAction SilentlyContinue
    $env:AJAZZ_SETUP_TEST_GAP = $null
}
Assert ($changing.WaitForExit(60000)) 'the failed replacement ends'
Assert ($changing.ExitCode -eq 20) 'setup reports that the regular app was not removed'
Assert ((Test-Path $regular) -and (Test-Path $regularKey)) 'the regular app is still installed'
Assert ((Get-StartCommand 'AJAZZBatteryTray') -eq "`"$regular`"") 'the regular app still starts with Windows'
Assert ($null -eq (Get-StartCommand)) 'the program does not start with Windows next to it'
Move-Item -Force "$uninstaller.kept" $uninstaller

$running = Start-StandIn $regular -Installed
Assert ((Invoke-Program $Setup $silent) -eq 0) 'running setup again replaces the running regular app'
Assert ($running.WaitForExit(1000)) 'the regular app was closed'
foreach ($other in $others) {
    Assert (-not $other.HasExited) 'a program of the same name in another folder still runs'
    $other.Kill()
    $other.WaitForExit()
}
Remove-Item -Recurse $elsewhere
Assert (Test-Path $program) 'the program is in the folder of the regular app'
Assert (-not (Test-Path $regular)) 'the file of the regular app is gone'
Assert (-not (Test-Path $regularKey)) 'the regular app is no longer listed in Windows'
Assert ($null -eq (Get-StartCommand 'AJAZZBatteryTray')) 'the regular app does not start with Windows'
Assert ((Get-StartCommand) -eq "`"$program`"") 'the program starts with Windows instead'

# Remove the program from that folder. Its uninstaller has the next free number.
function Remove-Replacement {
    $remover = (Get-ChildItem $folder 'unins*.exe').FullName
    Assert (@($remover).Count -eq 1) 'one uninstaller is left'
    $null = Invoke-Program $remover $silent
    Assert (Wait-Until { -not (Test-Path $program) }) 'the program is removed from that folder'
    Assert (Wait-Until { Test-LockFree }) 'the lock is given back'
}
Remove-Replacement

# Nobody may change the start-up entries: setup must say so.
Assert ((Invoke-Program $RegularSetup $silent) -eq 0) 'the regular app is installed again'
Set-StartCommand "`"$regular`"" 'AJAZZBatteryTray'
$user = [Security.Principal.WindowsIdentity]::GetCurrent().User
$deny = [Security.AccessControl.RegistryAccessRule]::new($user, 'SetValue', 'Deny')
# Opened before the change: Set-Acl could not undo it, as it asks for the
# right that is taken away here.
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey(
    'Software\Microsoft\Windows\CurrentVersion\Run', 'ReadWriteSubTree', 'ChangePermissions, ReadPermissions')
$rights = $key.GetAccessControl('Access')
$rights.AddAccessRule($deny)
$key.SetAccessControl($rights)
try {
    Assert ((Invoke-Program $Setup $silent) -eq 21) 'setup reports that the program does not start with Windows'
} finally {
    $rights.RemoveAccessRuleSpecific($deny)
    $key.SetAccessControl($rights)
    $key.Dispose()
}
Assert ((Test-Path $program) -and -not (Test-Path $regular)) 'the regular app is replaced all the same'
Assert ((Get-StartCommand 'AJAZZBatteryTray') -eq "`"$regular`"") 'the old start-up entry is kept'
Remove-ItemProperty $runKey 'AJAZZBatteryTray'
Remove-Replacement
