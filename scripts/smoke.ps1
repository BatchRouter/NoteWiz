param([Parameter(Mandatory)][string]$Archive)
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ("NoteWiz-" + [guid]::NewGuid())
Expand-Archive -LiteralPath $Archive -DestinationPath $root
$exe=Join-Path $root 'NoteWiz.exe'
$vault=New-Item -ItemType Directory -Path (Join-Path $root 'Test vault')
Set-Content -LiteralPath (Join-Path $vault 'Welcome.md') -Value '# Welcome to the test vault'
$p=Start-Process -FilePath $exe -ArgumentList ('"'+$vault.FullName+'"') -PassThru -WindowStyle Hidden
for($i=0; $i -lt 100; $i++){
    Start-Sleep -Milliseconds 150
    $p.Refresh()
    if($p.HasExited){throw "Early exit $($p.ExitCode)"}
    if($p.MainWindowTitle -eq "NoteWiz" -and $p.Responding){break}
}
if($p.MainWindowTitle -ne 'NoteWiz'){throw "No NoteWiz window for test PID $($p.Id)"}
Start-Sleep -Milliseconds 800
if(!$p.Responding){throw 'Window unresponsive'}
if(!$p.CloseMainWindow() -or !$p.WaitForExit(10000) -or $p.ExitCode -ne 0){throw 'Failed graceful shutdown'}
if((Get-Content (Join-Path $vault 'Welcome.md') -Raw).Trim() -ne '# Welcome to the test vault'){throw 'Unexpected file change'}
"Packaged NoteWiz window responded and closed cleanly. Test folder $root"
