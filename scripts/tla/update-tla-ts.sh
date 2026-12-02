#!/bin/sh
# Moves the pinned tla-ts to its latest release and refreshes the lockfile.
set -e
cd "$(dirname "$0")"
npm install --no-audit --no-fund --save-exact tla-ts@latest
node -e 'console.log("tla-ts", require("./node_modules/tla-ts/package.json").version)'
