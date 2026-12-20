#!/usr/bin/env bash
# Build (once) the bench image = pinned base + tools from tools.lock, each checked against its sha256.
# Prints the image tag. The tag hashes the base digest and tools.lock: any change gives a new image.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
base=$(cat "$here/image.lock")
tag="hopla-bench-tools:$(cat "$here/image.lock" "$here/tools.lock" "$0" | sha256sum | cut -c1-16)"
if docker image inspect "$tag" >/dev/null 2>&1; then echo "$tag"; exit 0; fi
ctx=$(mktemp -d); trap 'rm -rf "$ctx"' EXIT
mkdir "$ctx/bin"
grep -v '^#' "$here/tools.lock" | while read -r name version url sum; do
  [ -n "$name" ] || continue
  curl -sSfL --proto =https --tlsv1.2 -o "$ctx/$name.tgz" "$url" >&2
  echo "$sum  $ctx/$name.tgz" | sha256sum -c --quiet - >&2 || { echo "sha256 mismatch for $name $version" >&2; exit 1; }
  tar -xzf "$ctx/$name.tgz" -C "$ctx" --no-same-owner
  install -m 0755 "$ctx/$name-$version-x86_64-unknown-linux-musl/$name" "$ctx/bin/$name"
done
cat > "$ctx/Dockerfile" <<DOCKER
FROM $base
COPY bin/ /usr/local/bin/
DOCKER
docker build -q -t "$tag" --label hopla-bench-image=1 "$ctx" >&2
echo "$tag"
