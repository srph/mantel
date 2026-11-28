# Removes the app, its autostart entry, its shortcut and the widget. Your data in %APPDATA%\Mantel is kept.
$dest = Join-Path $env:LOCALAPPDATA 'Mantel'
$exe = Join-Path $dest 'mantel.exe'

if (Get-Process mantel -ErrorAction SilentlyContinue) {
    if (Test-Path $exe) { & $exe --quit }
    Start-Sleep -Milliseconds 800
    Get-Process mantel -ErrorAction SilentlyContinue | Stop-Process -Force
}

$rainmeter = @(
    "$env:ProgramW6432\Rainmeter\Rainmeter.exe",
    "$env:ProgramFiles\Rainmeter\Rainmeter.exe",
    "${env:ProgramFiles(x86)}\Rainmeter\Rainmeter.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($rainmeter -and (Get-Process Rainmeter -ErrorAction SilentlyContinue)) {
    & $rainmeter !DeactivateConfig 'Mantel\Widget'
    Start-Sleep -Milliseconds 800
}

$skins = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Rainmeter\Skins'
$ini = Join-Path $env:APPDATA 'Rainmeter\Rainmeter.ini'
if (Test-Path $ini) {
    $line = Select-String -Path $ini -Pattern '^SkinPath=(.+)$' | Select-Object -First 1
    if ($line) { $skins = $line.Matches[0].Groups[1].Value.TrimEnd('\') }
}
$skin = Join-Path $skins 'Mantel'
if (Test-Path $skin) { Remove-Item $skin -Recurse -Force }

Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Mantel' -ErrorAction SilentlyContinue
$shortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Mantel.lnk'
if (Test-Path $shortcut) { Remove-Item $shortcut -Force }
if (Test-Path $dest) { Remove-Item $dest -Recurse -Force }
"Mantel removed. Timers and alarms are still in $env:APPDATA\Mantel."
