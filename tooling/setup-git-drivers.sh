#!/usr/bin/env bash
# Configure local git merge driver for compiler/pins/*-roots.json.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"

git -C "$root" config merge.cinch-roots.name "Cinch canonical 3-way set merge for compiler/pins/*-roots.json"
git -C "$root" config merge.cinch-roots.driver "\"$root/tooling/merge-roots-driver.sh\" %O %A %B"

echo "Configured git merge driver: merge.cinch-roots"
echo "Note for jj users: add the following to ~/.config/jj/config.toml to resolve roots conflicts automatically:"
cat <<EOF

[merge-tools.cinch-roots]
program = "$root/tooling/merge-roots-driver.sh"
merge-args = ["\$base", "\$left", "\$right"]
EOF
