# Try the account check of a setup program with a second account.
New-Item -ItemType Directory -Force C:\probe | Out-Null
icacls C:\probe /grant 'Everyone:(OI)(CI)F' | Out-Null
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /Q /OC:\probe probe.iss
Write-Host "RESULT iscc $LASTEXITCODE; whoami $(whoami); session $((Get-Process -Id $PID).SessionId)"
$silent = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'
$password = ConvertTo-SecureString "Aa1!$([guid]::NewGuid())" -AsPlainText -Force
New-LocalUser probeadmin -Password $password | Out-Null
Add-LocalGroupMember Administrators probeadmin
$other = [pscredential]::new('probeadmin', $password)
foreach ($as in @{}, @{ Credential = $other; WorkingDirectory = 'C:\probe' }) {
    foreach ($file in 'C:\probe\probe-setup.exe', 'C:\probe\app\unins000.exe') {
        try {
            $run = Start-Process $file -ArgumentList $silent -PassThru -Wait @as
            Write-Host "RESULT $file exit $($run.ExitCode)"
        } catch { Write-Host "RESULT $file $($_.Exception.Message)" }
        Start-Sleep 3
    }
}
$run = Start-Process C:\Windows\System32\PING.EXE '-n 30 127.0.0.1' -PassThru -Credential $other -WorkingDirectory C:\probe
Start-Sleep 2
Get-Process PING -IncludeUserName | ForEach-Object { Write-Host "RESULT ping $($_.UserName) $($_.SessionId) $($_.Path)" }
Get-Content C:\probe\out.txt | ForEach-Object { Write-Host "RESULT $_" }
