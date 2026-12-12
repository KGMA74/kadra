#!/usr/bin/env bash
# Télécharge ffmpeg/ffprobe statiques (macOS ou Linux) et les installe comme sidecars Tauri.
# Chaque archive est vérifiée avec le SHA-256 publié par ffmpeg.martin-riedl.de.
# Sous Windows : scripts/fetch-ffmpeg.ps1.
set -euo pipefail

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) os=macos arch=arm64 triple=aarch64-apple-darwin ;;
  Darwin-x86_64) os=macos arch=amd64 triple=x86_64-apple-darwin ;;
  Linux-x86_64) os=linux arch=amd64 triple=x86_64-unknown-linux-gnu ;;
  Linux-aarch64) os=linux arch=arm64 triple=aarch64-unknown-linux-gnu ;;
  *)
    echo "plateforme non prise en charge : $(uname -sm)" >&2
    exit 1
    ;;
esac

dest="$(cd "$(dirname "$0")/.." && pwd)/src-tauri/binaries"
mkdir -p "$dest"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

sha256() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | awk '{print $1}'
}

for tool in ffmpeg ffprobe; do
  target="$dest/$tool-$triple"
  if [[ -f "$target" && "${1:-}" != "--force" ]]; then
    echo "$tool est déjà installé (--force pour le remplacer)."
    continue
  fi

  # La version stable si elle existe pour cette plateforme, sinon la plus récente.
  url=""
  for channel in release snapshot; do
    redirect="https://ffmpeg.martin-riedl.de/redirect/latest/$os/$arch/$channel/$tool.zip"
    if url=$(curl -fsSLI --retry 5 --retry-all-errors --retry-delay 10 -o /dev/null -w '%{url_effective}' "$redirect"); then
      break
    fi
    url=""
  done

  if [[ -z "$url" ]]; then
    echo "$tool est introuvable pour $os/$arch" >&2
    exit 1
  fi

  echo "Téléchargement de $url"
  curl -fsSL --retry 5 --retry-all-errors --retry-delay 10 -o "$work/$tool.zip" "$url"

  expected=$(curl -fsSL --retry 5 --retry-all-errors --retry-delay 10 "$url.sha256" | awk '{print $1}')
  actual=$(sha256 "$work/$tool.zip")
  if [[ "$actual" != "$expected" ]]; then
    echo "SHA-256 inattendu pour $tool : $actual (attendu : $expected)" >&2
    exit 1
  fi

  mkdir -p "$work/$tool"
  unzip -q -o "$work/$tool.zip" -d "$work/$tool"

  binary=$(find "$work/$tool" -type f -name "$tool" | head -n 1)
  if [[ -z "$binary" ]]; then
    echo "$tool est absent de l'archive" >&2
    exit 1
  fi

  install -m 755 "$binary" "$target"
done

echo "Installés dans $dest"
