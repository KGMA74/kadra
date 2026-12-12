#!/usr/bin/env bash
# Compile whisper.cpp (macOS ou Linux) et télécharge son modèle, pour la transcription
# locale. Demande git, cmake et un compilateur C++.
# Sous Windows : scripts/fetch-whisper.ps1.
set -euo pipefail

# Version b5907, la même que sous Windows. L'empreinte du commit garantit le contenu.
repo=https://github.com/ggml-org/whisper.cpp.git
commit=5eaee0cc9024eb9e9a99469199920c8b7f5cb9ec
model_url=https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin
model_hash=ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb

dest="$(cd "$(dirname "$0")/.." && pwd)/src-tauri/binaries/whisper"

if [[ -x "$dest/whisper-cli" && -f "$dest/model.bin" && "${1:-}" != "--force" ]]; then
  echo "whisper est déjà installé (--force pour le remplacer)."
  exit 0
fi

mkdir -p "$dest"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

sha256() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | awk '{print $1}'
}

git init -q "$work/src"
git -C "$work/src" fetch -q --depth 1 "$repo" "$commit"
git -C "$work/src" checkout -q FETCH_HEAD

# Un seul fichier, sans bibliothèque à côté, qui ne dépend pas du processeur de cette
# machine. Sans Metal : le calage des mots se fait sur le processeur partout.
export MACOSX_DEPLOYMENT_TARGET=11.0
cmake -S "$work/src" -B "$work/build" \
  -DCMAKE_BUILD_TYPE=Release \
  -DBUILD_SHARED_LIBS=OFF \
  -DGGML_NATIVE=OFF \
  -DGGML_OPENMP=OFF \
  -DGGML_METAL=OFF \
  -DWHISPER_BUILD_TESTS=OFF \
  -DWHISPER_BUILD_SERVER=OFF
cmake --build "$work/build" --target whisper-cli --parallel 4

echo "Téléchargement de $model_url"
curl -fsSL --retry 5 --retry-all-errors --retry-delay 10 -o "$work/model.bin" "$model_url"

actual=$(sha256 "$work/model.bin")
if [[ "$actual" != "$model_hash" ]]; then
  echo "SHA-256 inattendu pour le modèle : $actual" >&2
  exit 1
fi

install -m 755 "$work/build/bin/whisper-cli" "$dest/whisper-cli"
install -m 644 "$work/src/LICENSE" "$dest/LICENSE.txt"
install -m 644 "$work/model.bin" "$dest/model.bin"

echo "Installés dans $dest"
