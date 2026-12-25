param([switch]$Disable)

$ErrorActionPreference = 'Stop'
$path = Join-Path ([Environment]::GetFolderPath('Startup')) 'Keyra.lnk'
$build = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\target\release\keyra.exe'))
$installDir = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Keyra'
$exe = Join-Path $installDir 'keyra.exe'
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($path)
if ((Test-Path -LiteralPath $path) -and ($link.TargetPath -notin @($build, $exe) -or $link.Arguments)) {
    throw "Another shortcut already exists: $path"
}
if ($Disable) {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    return
}
if (!(Test-Path -LiteralPath $build -PathType Leaf)) { throw 'Run cargo build --release --locked first.' }
if (Get-Process -Name keyra -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) {
    throw 'Quit Keyra from the tray before updating.'
}
[void](New-Item -Path $installDir -ItemType Directory -Force)
$staged = Join-Path $installDir ('keyra-' + [guid]::NewGuid().ToString('N') + '.tmp')
try {
    Copy-Item -LiteralPath $build -Destination $staged
    if (Test-Path -LiteralPath $exe) {
        [IO.File]::Replace($staged, $exe, (Join-Path $installDir 'keyra.previous.exe'))
    } else {
        [IO.File]::Move($staged, $exe)
    }
} finally {
    if (Test-Path -LiteralPath $staged) { Remove-Item -LiteralPath $staged }
}
$aliases = Join-Path $installDir 'aliases.txt'
if (!(Test-Path -LiteralPath $aliases)) {
    Set-Content -LiteralPath $aliases -Value '# Example: gc=Google Chrome' -Encoding UTF8
}
$link.TargetPath = $exe
$link.WorkingDirectory = $installDir
$link.IconLocation = "$exe,0"
$link.Save()
