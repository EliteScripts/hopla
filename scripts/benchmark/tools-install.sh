#!/usr/bin/env bash
# Install the tools pinned in tools.lock into DIR, each archive checked against its sha256.
# Used by the bench image (tools-image.sh) and by CI (fixtures use sccache).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
dst=${1:?usage: tools-install.sh DIR}
mkdir -p "$dst"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
grep -v '^#' "$here/tools.lock" | while read -r name version url sum; do
  [ -n "$name" ] || continue
  curl -sSfL --proto =https --tlsv1.2 -o "$tmp/$name.tgz" "$url"
  echo "$sum  $tmp/$name.tgz" | sha256sum -c --quiet - || { echo "sha256 mismatch for $name $version" >&2; exit 1; }
  tar -xzf "$tmp/$name.tgz" -C "$tmp" --no-same-owner
  install -m 0755 "$tmp/$name-$version-x86_64-unknown-linux-musl/$name" "$dst/$name"
done
