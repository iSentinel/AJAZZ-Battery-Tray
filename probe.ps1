# Read the sender name stored in Start menu shortcuts.
$shell = New-Object -ComObject Shell.Application
Get-ChildItem "$env:ProgramData\Microsoft\Windows\Start Menu\Programs", "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter *.lnk | ForEach-Object {
    $id = $shell.NameSpace($_.DirectoryName).ParseName($_.Name).ExtendedProperty('System.AppUserModel.ID')
    Write-Host "RESULT $($_.Name): $id"
}
