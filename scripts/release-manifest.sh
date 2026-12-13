#!/usr/bin/env bash
# Writes manifest.json for a gitvmf release from the files in a folder.
#
# Usage: release-manifest.sh <version> <folder> <download address> <notes address>
#
# The download address is where the files are published (each file is
# <download address>/<name>). The format is described in docs/releases.md.
set -euo pipefail

if [ $# -ne 4 ]; then
  echo "usage: $0 <version> <folder> <download address> <notes address>" >&2
  exit 2
fi
version=$1
folder=$2
base=$3
notes=$4

# Kind and platform of each release file.
describe() {
  case "$1" in
    gitvmf.exe) echo "cli windows-x64" ;;
    gitvmf-linux-x64) echo "cli linux-x64" ;;
    gitvmf-gui-portable.zip) echo "gui-portable windows-x64" ;;
    gitvmf-gui-setup.exe) echo "gui-setup windows-x64" ;;
    *) return 1 ;;
  esac
}

entries=()
for path in "$folder"/*; do
  name=$(basename "$path")
  info=$(describe "$name") || continue
  read -r kind platform <<<"$info"
  sha=$(sha256sum "$path" | cut -d' ' -f1)
  size=$(wc -c <"$path" | tr -d ' ')
  entries+=("    {\"name\": \"$name\", \"kind\": \"$kind\", \"platform\": \"$platform\", \"url\": \"$base/$name\", \"sha256\": \"$sha\", \"size\": $size}")
done
if [ ${#entries[@]} -eq 0 ]; then
  echo "no release files in $folder" >&2
  exit 1
fi

{
  printf '{\n  "format": 1,\n  "version": "%s",\n  "published": "%s",\n  "notes": "%s",\n  "files": [\n' \
    "$version" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$notes"
  last=$((${#entries[@]} - 1))
  for i in "${!entries[@]}"; do
    if [ "$i" -lt "$last" ]; then printf '%s,\n' "${entries[$i]}"; else printf '%s\n' "${entries[$i]}"; fi
  done
  printf '  ]\n}\n'
} >"$folder/manifest.json"
echo "wrote $folder/manifest.json with ${#entries[@]} files"
