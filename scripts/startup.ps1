param([switch]$Disable)

$ErrorActionPreference = 'Stop'
$path = Join-Path ([Environment]::GetFolderPath('Startup')) 'Keyra.lnk'
$exe = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\target\release\keyra.exe'))
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($path)
if ((Test-Path -LiteralPath $path) -and ($link.TargetPath -ne $exe -or $link.Arguments)) {
    throw "Another shortcut already exists: $path"
}
if ($Disable) {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    return
}
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Run cargo build --release --locked first.' }
$link.TargetPath = $exe
$link.WorkingDirectory = Split-Path $exe
$link.Save()
