# Removes the app, its autostart entry, its shortcut and the widget. Your data in %APPDATA%\tick is kept.
$dest = Join-Path $env:LOCALAPPDATA 'tick'
$exe = Join-Path $dest 'tick.exe'

if (Get-Process tick -ErrorAction SilentlyContinue) {
    if (Test-Path $exe) { & $exe --quit }
    Start-Sleep -Milliseconds 800
    Get-Process tick -ErrorAction SilentlyContinue | Stop-Process -Force
}

$rainmeter = @(
    "$env:ProgramW6432\Rainmeter\Rainmeter.exe",
    "$env:ProgramFiles\Rainmeter\Rainmeter.exe",
    "${env:ProgramFiles(x86)}\Rainmeter\Rainmeter.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($rainmeter -and (Get-Process Rainmeter -ErrorAction SilentlyContinue)) {
    & $rainmeter !DeactivateConfig 'tick\Widget'
    Start-Sleep -Milliseconds 800
}

$skins = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Rainmeter\Skins'
$ini = Join-Path $env:APPDATA 'Rainmeter\Rainmeter.ini'
if (Test-Path $ini) {
    $line = Select-String -Path $ini -Pattern '^SkinPath=(.+)$' | Select-Object -First 1
    if ($line) { $skins = $line.Matches[0].Groups[1].Value.TrimEnd('\') }
}
$skin = Join-Path $skins 'tick'
if (Test-Path $skin) { Remove-Item $skin -Recurse -Force }

Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'tick' -ErrorAction SilentlyContinue
$shortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\tick.lnk'
if (Test-Path $shortcut) { Remove-Item $shortcut -Force }
if (Test-Path $dest) { Remove-Item $dest -Recurse -Force }
"tick removed. Timers and alarms are still in $env:APPDATA\tick."
