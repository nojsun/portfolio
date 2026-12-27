#!/usr/bin/env bash
# Rebuilds static/vendor/three.js. Only needed to update three.js or to use
# another part of it (list it in entry.js); the site itself builds with Rust alone.
set -euo pipefail
cd "$(dirname "$0")"
npm ci
npx esbuild entry.js --bundle --minify --format=esm --target=es2022 --legal-comments=eof --outfile=../../static/vendor/three.js
ls -l ../../static/vendor/three.js
