[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
# The progress bar slows Invoke-WebRequest considerably in Windows PowerShell 5.1.
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
if (!$env:LOCALAPPDATA) { throw 'Run this script from a Windows user account.' }
# When PowerShell 7 starts Windows PowerShell, the child inherits a module path
# that hides its own modules. Use the Windows PowerShell defaults instead, and
# rely on .NET for hashing and ZIP extraction rather than script modules.
if ($PSVersionTable.PSEdition -eq 'Desktop') {
    $env:PSModulePath = @(
        (Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'WindowsPowerShell\Modules'),
        (Join-Path $env:ProgramFiles 'WindowsPowerShell\Modules'),
        (Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\Modules')
    ) -join ';'
}
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Get-Sha256 {
    param([string]$Path)
    $stream = [IO.File]::OpenRead($Path)
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        return ([BitConverter]::ToString($sha.ComputeHash($stream))).Replace('-', '')
    } finally {
        $sha.Dispose()
        $stream.Dispose()
    }
}

$root = Join-Path $env:LOCALAPPDATA 'ByteCraft/beta-engines'
New-Item -Path $root -ItemType Directory -Force | Out-Null
# Keep a record of the most recent setup for troubleshooting.
Start-Transcript -Path (Join-Path $env:LOCALAPPDATA 'ByteCraft/engine-setup.log') -Force | Out-Null

function Install-Engine {
    param(
        [string]$Name,
        [string]$Uri,
        [string]$Hash,
        [string]$Executable,
        [switch]$UseTar
    )

    $destination = Join-Path $root $Name
    if (Test-Path -LiteralPath (Join-Path $destination "bin/$Executable") -PathType Leaf) {
        Write-Output "$Name is already installed."
        return
    }
    if (Test-Path -LiteralPath $destination) {
        # Only a verified engine is moved into place, so this is a damaged copy.
        Write-Output "Replacing the incomplete $Name directory."
        Remove-Item -LiteralPath $destination -Recurse -Force
    }
    $work = Join-Path $root ([Guid]::NewGuid().ToString())
    New-Item -Path $work -ItemType Directory | Out-Null
    try {
        $archive = Join-Path $work ([IO.Path]::GetFileName(([uri]$Uri).AbsolutePath))
        Write-Output "Downloading $Name..."
        for ($attempt = 1; ; $attempt++) {
            try {
                Invoke-WebRequest -Uri $Uri -OutFile $archive -UseBasicParsing
                break
            } catch {
                if ($attempt -ge 3) { throw }
                Write-Output "Download attempt $attempt for $Name failed. Retrying."
                Start-Sleep -Seconds (5 * $attempt)
            }
        }
        if ((Get-Sha256 $archive) -ne $Hash) {
            throw "$Name did not match the expected SHA-256 checksum."
        }
        $extract = Join-Path $work 'extracted'
        if ($UseTar) {
            New-Item -Path $extract -ItemType Directory | Out-Null
            & "$env:WINDIR/System32/tar.exe" -xf $archive -C $extract
            if ($LASTEXITCODE -ne 0) { throw "Could not extract $Name." }
        } else {
            # .NET rejects entries that would extract outside the destination.
            [IO.Compression.ZipFile]::ExtractToDirectory($archive, $extract)
        }
        $programs = @(Get-ChildItem -LiteralPath $extract -Filter $Executable -Recurse -File |
            Where-Object { $_.Directory.Name -eq 'bin' })
        if ($programs.Count -ne 1) { throw "Unexpected directory layout for $Name." }

        # Keep sibling directories and DLLs in the upstream layout.
        [IO.Directory]::Move($programs[0].Directory.Parent.FullName, $destination)
        Write-Output "Installed $Name."
    } finally {
        Remove-Item -LiteralPath $work -Recurse -Force
    }
}

$engines = @(
    { Install-Engine 'qpdf-12.4.3' 'https://github.com/qpdf/qpdf/releases/download/v12.4.3/qpdf-12.4.3-msvc64.zip' 'CA71E0CF021BA87613D791AC4C5CE735C10B6E21AEE3ED1DAE40A87F48CB7E30' 'qpdf.exe' },
    { Install-Engine 'ffmpeg-9.0.2' 'https://github.com/GyanD/codexffmpeg/releases/download/9.0.2/ffmpeg-9.0.2-essentials_build.7z' '4705843CCAAF54257C16AD90F3E952ECE33C17DF964ECF7BFDBB0F49C7171077' 'ffmpeg.exe' -UseTar },
    { Install-Engine 'poppler-26.09.0' 'https://github.com/oschwartz10612/poppler-windows/releases/download/v26.09.0-0/Release-26.09.0-0.zip' '7A6F256A0DDF7536182246A5733331BF4677CBCC34F4663774947AD34556C8D0' 'pdftocairo.exe' },
    { Install-Engine 'webp-1.6.0' 'https://storage.googleapis.com/downloads.webmproject.org/releases/webp/libwebp-1.6.0-windows-x64.zip' '48886F506B21F62E4661F0F4CBFCA19800897C385128E8902542D29A950C93F1' 'cwebp.exe' }
)

$failures = 0
foreach ($engine in $engines) {
    try {
        & $engine
    } catch {
        $failures++
        Write-Output "Setup failed: $($_.Exception.Message)"
    }
}
if ($failures -gt 0) {
    Write-Output "$failures engine(s) could not be installed. Check the Internet connection and run setup again."
    Stop-Transcript | Out-Null
    exit 1
}
Write-Output 'All ByteCraft engines are ready.'
Stop-Transcript | Out-Null
