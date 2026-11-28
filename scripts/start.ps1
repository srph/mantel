# Opens the tick window. If the app is already running, this brings its window forward.
$exe = Join-Path $env:LOCALAPPDATA 'tick\tick.exe'
if (-not (Test-Path $exe)) { throw "tick isn't installed yet. Run 'make install' first." }
Start-Process $exe
