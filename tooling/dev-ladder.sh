#!/usr/bin/env bash
# Resolve main once per revision. Only the explicit release command may build
# a ladder. A cache miss in the edit loop must not start a cold bootstrap.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
mode=${1:-modules}
if (($#)); then shift; fi
case "$mode" in
  -h|--help)
    cat <<'HELP'
tooling/dev-ladder.sh modules [--from LADDER] [module-build options]
tooling/dev-ladder.sh release [--from LADDER] [nix build options]

Use a trusted, checked ladder directory or fetch the local main commit from
the Nix cache. Modules links a writable development compiler in build/modules.
Release runs the full Nix checks, with output linked at build/release.
HELP
    exit 0 ;;
  modules|release) ;;
  *) echo "Expected modules or release. See --help." >&2; exit 2 ;;
esac
nix_build=(nix --extra-experimental-features 'nix-command flakes' build --accept-flake-config)
if [[ ${1:-} == --from ]]; then
  base=$(cd "${2:?--from requires a ladder directory}" && pwd -P)
  shift 2
else
  # Keep an existing lane on its own base if another lane lands first.
  rev=$(git merge-base HEAD refs/heads/main)
  repo=$(git rev-parse --path-format=absolute --git-common-dir)
  link="$root/build/nix-main/$rev"
  if [[ ! -x "$link/stage3/cinch" ]]; then
    mkdir -p "$root/build/nix-main"
    if ! "${nix_build[@]}" --max-jobs 0 --builders '' --out-link "$link" \
      "git+file://$repo?ref=main&rev=$rev#cinch-ladder"; then
      echo "Cannot fetch the checked main ladder ($rev). Supply --from DIR or use tooling/module-build.sh for a local seed." >&2
      exit 1
    fi
  fi
  base=$(cd "$link" && pwd -P)
fi
if [[ ! -x "$base/stage3/cinch" || ! -f "$base/stage3/stage.json" ]]; then
  echo "Missing checked Stage 3 in $base" >&2
  exit 1
fi
if [[ $mode == modules ]]; then
  # Other lanes can add speculative roots to the global cache, invalidating
  # checked modules even on an unchanged checkout. Keep local reuse enabled.
  export CINCH_SHARED_CACHE="${CINCH_SHARED_CACHE:-0}"
  exec tooling/module-build.sh --from-ladder "$base" "$@"
fi
mkdir -p build
# Older outputs lack the object index and profile. Do not infer backend
# compatibility from a filename or trust a local cache inside a Nix build.
if [[ -d "$base/reuse/shard-cache" && -d "$base/reuse/pgo" ]]; then
  exec "${nix_build[@]}" --out-link build/release --impure --file tooling/nix/local.nix \
    --argstr previous "$base" ladder "$@"
fi
echo "No release cache in this ladder. Building the checked Nix output for this checkout." >&2
exec "${nix_build[@]}" --out-link build/release .#cinch-ladder "$@"
