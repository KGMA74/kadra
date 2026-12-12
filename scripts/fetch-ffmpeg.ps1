# Télécharge ffmpeg/ffprobe (Windows x64) et les installe comme sidecars Tauri.
# L'archive est vérifiée avec le SHA-256 publié par gyan.dev.
#Requires -Version 7
param([switch]$Force)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$url = 'https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip'
$triple = 'x86_64-pc-windows-msvc'
$dest = Join-Path $PSScriptRoot '..' 'src-tauri' 'binaries'
$targets = 'ffmpeg', 'ffprobe' | ForEach-Object { Join-Path $dest "$_-$triple.exe" }

if (-not $Force -and -not ($targets | Where-Object { -not (Test-Path $_) })) {
    Write-Host 'ffmpeg et ffprobe sont déjà installés (-Force pour les remplacer).'
    exit 0
}

New-Item -ItemType Directory -Force $dest | Out-Null
$work = Join-Path ([IO.Path]::GetTempPath()) "kadra-ffmpeg-$([guid]::NewGuid())"
New-Item -ItemType Directory $work | Out-Null

try {
    $zip = Join-Path $work 'ffmpeg.zip'
    Write-Host "Téléchargement de $url"
    Invoke-WebRequest $url -OutFile $zip -MaximumRetryCount 5 -RetryIntervalSec 10

    $published = Invoke-WebRequest "$url.sha256" -MaximumRetryCount 5 -RetryIntervalSec 10
    $content = $published.Content
    if ($content -is [byte[]]) { $content = [Text.Encoding]::ASCII.GetString($content) }
    $expected = ($content.Trim() -split '\s+')[0]
    $actual = (Get-FileHash $zip -Algorithm SHA256).Hash
    if ($actual -ne $expected) { throw "SHA-256 inattendu : $actual (attendu : $expected)" }

    Expand-Archive $zip -DestinationPath (Join-Path $work 'out')
    foreach ($tool in 'ffmpeg', 'ffprobe') {
        $exe = Get-ChildItem (Join-Path $work 'out') -Recurse -Filter "$tool.exe" | Select-Object -First 1
        if (-not $exe) { throw "$tool.exe est absent de l'archive" }
        Copy-Item $exe.FullName (Join-Path $dest "$tool-$triple.exe") -Force
    }
    Write-Host "Installés dans $dest"
}
finally {
    Remove-Item -Recurse -Force $work
}
