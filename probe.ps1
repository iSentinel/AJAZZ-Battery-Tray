# Show what Windows answers about notifications of several senders.
$ErrorActionPreference = 'Continue'
[void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
[void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
Get-Service Wpn* | Format-Table Name, Status, StartType | Out-String | Write-Host
$ids = [ordered]@{
    known   = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
    unknown = 'iSentinel.Unknown'
    machine = 'iSentinel.ProbeMachine'
    user    = 'iSentinel.ProbeUser'
}
function Register([string]$Hive, [string]$Id) {
    $key = "${Hive}:\Software\Classes\AppUserModelId\$Id"
    $null = New-Item $key -Force
    $null = New-ItemProperty $key DisplayName -Value 'Probe' -Force
}
Register HKLM $ids.machine
Register HKCU $ids.user
Start-Sleep 5
function Ask($Notifier) {
    try { "$($Notifier.Setting)" } catch { "ERROR $($_.Exception.InnerException.HResult) $($_.Exception.Message)" }
}
foreach ($name in $ids.Keys) {
    $notifier = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($ids[$name])
    Write-Host "RESULT $name before: $(Ask $notifier)"
    $xml = New-Object Windows.Data.Xml.Dom.XmlDocument
    $xml.LoadXml('<toast><visual><binding template="ToastGeneric"><text>Probe</text></binding></visual></toast>')
    try { $notifier.Show((New-Object Windows.UI.Notifications.ToastNotification $xml)); Write-Host "RESULT $name show: ok" }
    catch { Write-Host "RESULT $name show: $($_.Exception.Message)" }
    foreach ($wait in 2, 8) { Start-Sleep $wait; Write-Host "RESULT $name after: $(Ask $notifier)" }
    try {
        $count = [Windows.UI.Notifications.ToastNotificationManager]::History.GetHistory($ids[$name]).Count
        Write-Host "RESULT $name history: $count"
    } catch { Write-Host "RESULT $name history: $($_.Exception.Message)" }
}
