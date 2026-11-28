# Opens the Mantel window. If the app is already running, this brings its window forward.
$exe = Join-Path $env:LOCALAPPDATA 'Mantel\mantel.exe'
if (-not (Test-Path $exe)) { throw "Mantel isn't installed yet. Run 'make install' first." }
Start-Process $exe
