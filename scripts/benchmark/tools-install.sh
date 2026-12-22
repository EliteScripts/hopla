#!/usr/bin/env bash
# Install the tools pinned in tools.lock for this host into DIR, each archive checked against its sha256.
# Used by the bench image (tools-image.sh) and by CI on Linux, macOS and Windows (fixtures use sccache).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
dst=${1:?usage: tools-install.sh DIR}
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  Darwin-arm64) target=aarch64-apple-darwin ;;
  MINGW64*-x86_64 | MSYS*-x86_64) target=x86_64-pc-windows-msvc ;;
  *) echo "no pinned tools for $(uname -s) $(uname -m)" >&2; exit 1 ;;
esac
if command -v sha256sum >/dev/null; then sum_check() { sha256sum -c --quiet -; }; else sum_check() { shasum -a 256 -c --quiet -; }; fi
mkdir -p "$dst"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
found=0
while read -r name version url sum; do
  case "$name" in '' | '#'*) continue ;; esac
  case "$url" in *"-$target.tar.gz") ;; *) continue ;; esac
  found=1
  curl -sSfL --proto =https --tlsv1.2 -o "$tmp/$name.tgz" "$url"
  echo "$sum  $tmp/$name.tgz" | sum_check || { echo "sha256 mismatch for $name $version" >&2; exit 1; }
  tar -xzf "$tmp/$name.tgz" -C "$tmp" --no-same-owner
  dir="$tmp/$name-$version-$target"
  exe=$name; [ -f "$dir/$name.exe" ] && exe=$name.exe
  cp "$dir/$exe" "$dst/$exe" && chmod 0755 "$dst/$exe"
done < "$here/tools.lock"
[ "$found" = 1 ] || { echo "tools.lock pins nothing for $target" >&2; exit 1; }
