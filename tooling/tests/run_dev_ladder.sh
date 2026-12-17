#!/usr/bin/env bash
# Run against a trusted ladder built from this checkout. Only edit a temporary
# source tree so this also works in a developer's dirty workspace.
set -euo pipefail
cd "$(dirname "$0")/../.."
base=$(cd "${1:?expected checked ladder directory}" && pwd -P)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/compiler"
cp -R compiler/cinch compiler/pins "$tmp/compiler/"
ln -s "$PWD/compiler/programs" "$tmp/compiler/programs"
for dir in seed packages tools tooling; do ln -s "$PWD/$dir" "$tmp/$dir"; done
cargo build --offline --release --manifest-path tools/cinch-tooling/Cargo.toml \
  --target-dir tools/cinch-tooling/target --bin cinch-tooling
out=$tmp/build/modules
run_build() {
  CINCH_ROOT="$tmp" tools/cinch-tooling/target/release/cinch-tooling module-build \
    --no-shared-cache --from-ladder "$base" -j 4 | tee "$tmp/report"
}
run_build
grep -q 'module build: 0 modules compiled .* 0 objects compiled' "$tmp/report"
grep -q 'entry: reused from ladder' "$tmp/report"

# Change a real diagnostic. Verify the resulting behavior and which objects
# were linked. A dependent rechecked to identical IR should stay prebuilt.
file=$tmp/compiler/cinch/bench-runner.cinch
sed 's/--save-baseline requires a non-empty name/ladder test diagnostic/' \
  "$file" > "$tmp/edited"
mv "$tmp/edited" "$file"
run_build
grep -q 'cinch/bench-runner: checked and emitted' "$tmp/report"
grep -q '"modules/cinch__bench-runner/objects' "$out/link-objects.json"
grep -q '/stage3/modules/cinch__pipeline/objects' "$out/link-objects.json"
"$out/cinch" bench --save-baseline > "$tmp/diagnostic" 2>&1 && exit 1
grep -q 'ladder test diagnostic' "$tmp/diagnostic"
run_build
grep -q 'module build: 0 modules compiled .* 0 objects compiled' "$tmp/report"

printf '\n' >> "$tmp/compiler/pins/library-object-roots.json"
if run_build 2>"$tmp/error"; then echo 'accepted mismatched roots' >&2; exit 1; fi
grep -q 'library pins differ' "$tmp/error"
