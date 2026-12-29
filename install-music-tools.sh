#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="$ROOT/.local/bin"
DENO_DIR="$ROOT/.deno/bin"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT
mkdir -p "$BIN_DIR" "$DENO_DIR"

case "$(uname -m)" in
  x86_64)
    YT_DLP_ASSET=yt-dlp_linux
    DENO_ASSET=deno-x86_64-unknown-linux-gnu
    ;;
  aarch64|arm64)
    YT_DLP_ASSET=yt-dlp_linux_aarch64
    DENO_ASSET=deno-aarch64-unknown-linux-gnu
    ;;
  *) echo "Unsupported architecture: $(uname -m)" >&2; exit 1 ;;
esac

echo "Installing yt-dlp..."
curl --retry 3 -fL "https://github.com/yt-dlp/yt-dlp/releases/latest/download/$YT_DLP_ASSET" \
  -o "$BIN_DIR/yt-dlp"
chmod 755 "$BIN_DIR/yt-dlp"

echo "Installing the Deno runtime required for YouTube extraction..."
curl --retry 3 -fL "https://github.com/denoland/deno/releases/latest/download/$DENO_ASSET.zip" \
  -o "$TMP_DIR/deno.zip"

if command -v python3 >/dev/null 2>&1; then
  python3 - "$TMP_DIR/deno.zip" "$DENO_DIR/deno" <<'PY'
import sys
import zipfile

archive, output = sys.argv[1:]
with zipfile.ZipFile(archive) as zipped:
    entry = next((item for item in zipped.infolist() if item.filename.rsplit("/", 1)[-1] == "deno"), None)
    if entry is None:
        raise SystemExit("The downloaded Deno archive did not contain the deno executable.")
    with zipped.open(entry) as source, open(output, "wb") as destination:
        while chunk := source.read(1024 * 1024):
            destination.write(chunk)
PY
else
  if ! command -v unzip >/dev/null 2>&1; then
    if command -v apt-get >/dev/null 2>&1; then
      apt-get update -qq
      apt-get install -y -qq unzip
    else
      echo "Install python3 or unzip in the host Shell, then run this script again." >&2
      exit 1
    fi
  fi
  unzip -p "$TMP_DIR/deno.zip" deno > "$DENO_DIR/deno"
fi

chmod 755 "$DENO_DIR/deno"
"$BIN_DIR/yt-dlp" --version
"$DENO_DIR/deno" --version | head -n 1
echo "Music tools installed. Restart Tunes so it can find .local/bin and .deno/bin."
