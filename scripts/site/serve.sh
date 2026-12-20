#!/usr/bin/env bash
# Build site data from the catalog, then serve the site on localhost only.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
python3 -I "$root/scripts/site/build.py"
port="${PORT:-8090}"
echo "http://127.0.0.1:$port/"
exec python3 -I -m http.server "$port" --bind 127.0.0.1 --directory "$root/site"
