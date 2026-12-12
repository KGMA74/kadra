# Télécharge whisper.cpp (Windows x64) et son modèle, pour la transcription locale.
# Les fichiers sont vérifiés avec leur SHA-256.
#Requires -Version 7
param([switch]$Force)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$zipUrl = 'https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip'
$zipHash = 'ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b'
$licenseUrl = 'https://raw.githubusercontent.com/ggml-org/whisper.cpp/5eaee0cc9024eb9e9a99469199920c8b7f5cb9ec/LICENSE'
$licenseHash = '94f29bbed6a22c35b992c5c6ebf0e7c92f13b836b90f36f461c9cf2f0f1d010d'
$modelUrl = 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin'
$modelHash = 'ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb'

$dest = Join-Path $PSScriptRoot '..' 'src-tauri' 'binaries' 'whisper'
$model = Join-Path $dest 'model.bin'
$exe = Join-Path $dest 'whisper-cli.exe'

if (-not $Force -and (Test-Path $exe) -and (Test-Path $model)) {
    Write-Host 'whisper est déjà installé (-Force pour le remplacer).'
    exit 0
}

function Get-Verified($url, $hash, $target) {
    Write-Host "Téléchargement de $url"
    Invoke-WebRequest $url -OutFile $target -MaximumRetryCount 5 -RetryIntervalSec 10
    $actual = (Get-FileHash $target -Algorithm SHA256).Hash
    if ($actual -ne $hash) { throw "SHA-256 inattendu pour $url : $actual" }
}

New-Item -ItemType Directory -Force $dest | Out-Null
$work = Join-Path ([IO.Path]::GetTempPath()) "kadra-whisper-$([guid]::NewGuid())"
New-Item -ItemType Directory $work | Out-Null

try {
    $zip = Join-Path $work 'whisper.zip'
    Get-Verified $zipUrl $zipHash $zip
    Expand-Archive $zip -DestinationPath (Join-Path $work 'out')
    $cli = Get-ChildItem (Join-Path $work 'out') -Recurse -Filter 'whisper-cli.exe' | Select-Object -First 1
    if (-not $cli) { throw "whisper-cli.exe est absent de l'archive" }
    Copy-Item $cli.FullName $exe -Force
    # Les autres bibliothèques de l'archive (SDL, serveur…) ne servent pas.
    Get-ChildItem $cli.DirectoryName -Filter '*.dll' |
        Where-Object Name -match '^(ggml|whisper|libwhisper|msvcp|vcruntime|vcomp|libomp)' |
        Copy-Item -Destination $dest -Force

    Get-Verified $licenseUrl $licenseHash (Join-Path $dest 'LICENSE.txt')

    $download = Join-Path $work 'model.bin'
    Get-Verified $modelUrl $modelHash $download
    Move-Item $download $model -Force
    Write-Host "Installés dans $dest"
}
finally {
    Remove-Item -Recurse -Force $work
}
