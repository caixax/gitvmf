#!/usr/bin/env bash
# Signs a release manifest with the release signing key (Ed25519, PEM) and
# writes the signature, in hex, to <manifest>.sig. Refuses keys that do not
# match the public key built into gitvmf.
#
# Usage: sign-manifest.sh <manifest.json> <key.pem>
set -euo pipefail

if [ $# -ne 2 ]; then
  echo "usage: $0 <manifest.json> <key.pem>" >&2
  exit 2
fi
manifest=$1
key=$2
here=$(cd "$(dirname "$0")" && pwd)

expected=$(grep -o 'PUBLIC_KEY: &str = "[0-9a-f]*"' "$here/../crates/gitvmf-core/src/update.rs" | grep -o '[0-9a-f]\{64\}')
actual=$(openssl pkey -in "$key" -pubout -outform DER | tail -c 32 | od -An -tx1 -v | tr -d ' \n')
if [ "$actual" != "$expected" ]; then
  echo "the signing key does not match PUBLIC_KEY in crates/gitvmf-core/src/update.rs" >&2
  exit 1
fi

signature=$(mktemp)
trap 'rm -f "$signature"' EXIT
openssl pkeyutl -sign -inkey "$key" -rawin -in "$manifest" -out "$signature"
od -An -tx1 -v "$signature" | tr -d ' \n' >"$manifest.sig"
echo "wrote $manifest.sig"
