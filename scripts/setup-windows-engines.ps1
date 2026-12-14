[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
if (!$env:LOCALAPPDATA) { throw 'Run this script from a Windows user account.' }

$root = Join-Path $env:LOCALAPPDATA 'ByteCraft/beta-engines'
New-Item -Path $root -ItemType Directory -Force | Out-Null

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
        throw "The engine directory is incomplete. Move it aside and run setup again. $destination"
    }
    $work = Join-Path $root ([Guid]::NewGuid().ToString())
    New-Item -Path $work -ItemType Directory | Out-Null
    try {
        $archive = Join-Path $work ([IO.Path]::GetFileName(([uri]$Uri).AbsolutePath))
        Invoke-WebRequest -Uri $Uri -OutFile $archive -UseBasicParsing
        if ((Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash -ne $Hash) {
            throw "$Name did not match the expected SHA-256 checksum."
        }
        $extract = Join-Path $work 'extracted'
        if ($UseTar) {
            New-Item -Path $extract -ItemType Directory | Out-Null
            & "$env:WINDIR/System32/tar.exe" -xf $archive -C $extract
            if ($LASTEXITCODE -ne 0) { throw "Could not extract $Name." }
        } else {
            Expand-Archive -LiteralPath $archive -DestinationPath $extract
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

Install-Engine 'qpdf-12.4.3' 'https://github.com/qpdf/qpdf/releases/download/v12.4.3/qpdf-12.4.3-msvc64.zip' 'CA71E0CF021BA87613D791AC4C5CE735C10B6E21AEE3ED1DAE40A87F48CB7E30' 'qpdf.exe'
Install-Engine 'ffmpeg-9.0.2' 'https://github.com/GyanD/codexffmpeg/releases/download/9.0.2/ffmpeg-9.0.2-essentials_build.7z' '4705843CCAAF54257C16AD90F3E952ECE33C17DF964ECF7BFDBB0F49C7171077' 'ffmpeg.exe' -UseTar
Install-Engine 'poppler-26.09.0' 'https://github.com/oschwartz10612/poppler-windows/releases/download/v26.09.0-0/Release-26.09.0-0.zip' '7A6F256A0DDF7536182246A5733331BF4677CBCC34F4663774947AD34556C8D0' 'pdftocairo.exe'
Install-Engine 'webp-1.6.0' 'https://storage.googleapis.com/downloads.webmproject.org/releases/webp/libwebp-1.6.0-windows-x64.zip' '48886F506B21F62E4661F0F4CBFCA19800897C385128E8902542D29A950C93F1' 'cwebp.exe'
