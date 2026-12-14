[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$FfmpegDirectory,
    [switch]$Restore
)

$ErrorActionPreference = 'Stop'
$directory = (Get-Item -LiteralPath $FfmpegDirectory).FullName
$executables = @('ffmpeg.exe', 'ffprobe.exe')
foreach ($name in $executables) {
    if (!(Test-Path -LiteralPath (Join-Path $directory $name) -PathType Leaf)) {
        throw "Cannot find $name in $directory"
    }
}

$compact = Join-Path $env:WINDIR 'System32/compact.exe'
$operation = if ($Restore) { '/U' } else { '/C' }
Push-Location -LiteralPath $directory
try {
    & $compact $operation /EXE:LZX @executables
    if ($LASTEXITCODE -ne 0) { throw 'Windows could not update engine compression.' }
    foreach ($name in $executables) {
        $version = & (Join-Path $directory $name) -version
        if ($LASTEXITCODE -ne 0) { throw "$name failed its version check." }
        $version | Select-Object -First 1
    }
} finally {
    Pop-Location
}
