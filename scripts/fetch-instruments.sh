#!/usr/bin/env bash
# Télécharge GeneralUser GS, la banque d'instruments échantillonnés des musiques de fond.
# Sans elle, Kadra joue ses musiques avec des sons de synthèse.
# Sous Windows : scripts/fetch-instruments.ps1.
set -euo pipefail

# Version 2.0.3.
base=https://raw.githubusercontent.com/mrbumpy409/GeneralUser-GS/684543d5e5efaef08d02be50dcda8d552478fa60
dest="$(cd "$(dirname "$0")/.." && pwd)/src-tauri/binaries/instruments"

if [[ -f "$dest/instruments.sf2" && "${1:-}" != "--force" ]]; then
  echo "Les instruments sont déjà installés (--force pour les remplacer)."
  exit 0
fi

mkdir -p "$dest"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

sha256() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | awk '{print $1}'
}

# Chemin dans le dépôt, SHA-256 attendu, nom final.
fetch() {
  echo "Téléchargement de $base/$1"
  curl -fsSL --retry 5 --retry-all-errors --retry-delay 10 -o "$work/$3" "$base/$1"

  local actual
  actual=$(sha256 "$work/$3")
  if [[ "$actual" != "$2" ]]; then
    echo "SHA-256 inattendu pour $1 : $actual" >&2
    exit 1
  fi
}

fetch documentation/LICENSE.txt \
  7b32efefdf95ce38a043799f0659853ddc00fbaa14d8c50f0aca16b9b8b405be LICENSE.txt
fetch GeneralUser-GS.sf2 \
  9575028c7a1f589f5770fccc8cff2734566af40cd26ed836944e9a5152688cfe instruments.sf2

install -m 644 "$work/LICENSE.txt" "$work/instruments.sf2" "$dest"

echo "Installés dans $dest"
