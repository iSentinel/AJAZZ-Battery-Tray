<#
.SYNOPSIS
    Check that a Windows EXE does (or does not) contain the update test hooks.

.DESCRIPTION
    The update test command and test switch are compiled only into CI test
    builds (dotnet publish -p:UpdateSelfTest=true). Release builds must not
    contain them. The single-file EXE keeps .NET text uncompressed (UTF-16),
    so a search of the file is enough.

.PARAMETER Path
    EXE to check.
.PARAMETER Expected
    Use this switch for a test build, which must contain the hooks.

.EXAMPLE
    ./tools/Assert-NoTestHooks.ps1 dist/app/AJAZZBatteryTray.exe
.EXAMPLE
    ./tools/Assert-NoTestHooks.ps1 dist/test-new/AJAZZBatteryTray.exe -Expected
#>
param(
    [Parameter(Mandatory)] [string] $Path,
    [switch] $Expected
)
$ErrorActionPreference = 'Stop'
$hooks = @('--self-test-portable-update', 'AJAZZ_TEST_FAIL_AFTER_UPDATE')
$bytes = [IO.File]::ReadAllBytes($Path)
# The text can start at an even or an odd byte in the file, so read the
# file as UTF-16 text from byte 0 and from byte 1.
$texts = @(
    [Text.Encoding]::Unicode.GetString($bytes),
    [Text.Encoding]::Unicode.GetString($bytes, 1, $bytes.Length - 1)
)
foreach ($hook in $hooks) {
    $found = ($texts[0].Contains($hook) -or $texts[1].Contains($hook))
    if ($found -ne [bool] $Expected) {
        $state = if ($found) { 'contains' } else { 'lacks' }
        throw "FAIL: $Path $state the update test hook $hook"
    }
}
$state = if ($Expected) { 'contains' } else { 'has no' }
Write-Host "PASS: $Path $state update test hooks"
