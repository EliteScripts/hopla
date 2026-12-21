#!/usr/bin/env bash
# Build (once) the bench image = pinned base + tools from tools.lock, each checked against its sha256.
# Prints the image tag. The tag hashes the base digest and tools.lock: any change gives a new image.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
base=$(cat "$here/image.lock")
tag="hopla-bench-tools:$(cat "$here/image.lock" "$here/tools.lock" "$0" "$here/tools-install.sh" | sha256sum | cut -c1-16)"
if docker image inspect "$tag" >/dev/null 2>&1; then echo "$tag"; exit 0; fi
ctx=$(mktemp -d); trap 'rm -rf "$ctx"' EXIT
"$here/tools-install.sh" "$ctx/bin" >&2
cat > "$ctx/Dockerfile" <<DOCKER
FROM $base
COPY bin/ /usr/local/bin/
DOCKER
docker build -q -t "$tag" --label hopla-bench-image=1 "$ctx" >&2
echo "$tag"
