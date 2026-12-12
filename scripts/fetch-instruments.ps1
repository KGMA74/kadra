# Télécharge GeneralUser GS, la banque d'instruments échantillonnés des musiques de fond.
# Sans elle, Kadra joue ses musiques avec des sons de synthèse.
# Les fichiers sont vérifiés avec leur SHA-256.
#Requires -Version 7
param([switch]$Force)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# Version 2.0.3.
$base = 'https://raw.githubusercontent.com/mrbumpy409/GeneralUser-GS/684543d5e5efaef08d02be50dcda8d552478fa60'
$files = @(
    @{
        Url  = "$base/GeneralUser-GS.sf2"
        Hash = '9575028C7A1F589F5770FCCC8CFF2734566AF40CD26ED836944E9A5152688CFE'
        Name = 'instruments.sf2'
    },
    @{
        Url  = "$base/documentation/LICENSE.txt"
        Hash = '7B32EFEFDF95CE38A043799F0659853DDC00FBAA14D8C50F0ACA16B9B8B405BE'
        Name = 'LICENSE.txt'
    }
)

$dest = Join-Path $PSScriptRoot '..' 'src-tauri' 'binaries' 'instruments'

if (-not $Force -and (Test-Path (Join-Path $dest 'instruments.sf2'))) {
    Write-Host 'Les instruments sont déjà installés (-Force pour les remplacer).'
    exit 0
}

New-Item -ItemType Directory -Force $dest | Out-Null

foreach ($file in $files) {
    $download = Join-Path $dest "$($file.Name).part"
    Write-Host "Téléchargement de $($file.Url)"
    Invoke-WebRequest $file.Url -OutFile $download -MaximumRetryCount 5 -RetryIntervalSec 10

    $actual = (Get-FileHash $download -Algorithm SHA256).Hash
    if ($actual -ne $file.Hash) {
        Remove-Item $download
        throw "SHA-256 inattendu pour $($file.Url) : $actual"
    }

    Move-Item $download (Join-Path $dest $file.Name) -Force
}

Write-Host "Installés dans $dest"
