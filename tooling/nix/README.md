# The bootstrap ladder as Nix outputs

A cold chain is two release cargo builds (the seed and the library
producer), the library object, three stage compiles and their links. These
derivations cut that into units a binary cache can serve separately, by what
invalidates each.

| Output | Key | Contents |
| --- | --- | --- |
| `cinch-bootstrap-tools` | Rust driver sources | bootstrap, IR sharding, staged targets and nightly CLIs |
| `cinch-gates-bench` | Rust gate sources | formal/TCB/ABI gates, HTTP conformance and engine benchmarks |
| `cinch-tooling`, `cinch-stdlib-bench` | Rust tooling and workload sources | incremental/frozen verification and public-library benchmarks |
| `cinch-malleable`, `cinch-unicode-tools`, `cinch-base32-bench` | Rust tool sources | syntax experiments, reproducible fixtures, and frozen-source Base32 benchmarks |
| `cinch-seed`, `cinch-provider` | a pinned revision and the Rust toolchain | the pinned Rust compiler |
| `cinch-pins` | both pins and the bootstrap driver | `stage0`, the source snapshots, the library object and runtime |
| `cinch-ladder` | the compiler sources at this commit | `cinch-pins` plus stages 1 to 3, after `cinch-bootstrap check` |

## Using a cache

```sh
cachix use cinch                      # once per machine

# Everything the pins determine, copied into a writable build tree. The next
# `tooling/bootstrap.sh build` starts at stage 1.
nix build .#cinch-pins -o build/pins
tooling/bootstrap.sh hydrate --from build/pins

# The checked stages for this commit, used where they are.
nix build .#cinch-ladder -o build/ladder
CINCH_BOOTSTRAP_BUILD=$(readlink -f build/ladder) \
  tooling/run-stage-targets.sh --stage 3 --out build/evidence ...
```

`cinch-pins` can be copied because its receipts hold hashes and no paths.
The seed inside it reads its runtime from the directory it was compiled in,
which for these outputs is the `cinch-seed` store path, so that path stays
in the closure and nothing has to be at a fixed location on the machine.
`cinch-ladder` is not: a stage 2 or 3 receipt covers `objects.json`, which
names the library object by absolute path, so the derivation builds with
`CINCH_BOOTSTRAP_BUILD` set to its own output and the tree is valid only
there. It is read-only, which suits a test run and not a rebuild; to iterate
on compiler sources, hydrate the pins and build.

Hydration is advisory. Every consumer re-verifies what it finds against the
pins, so a tree built for other pins is rebuilt, never trusted.

## Filling a cache

`.github/workflows/ladder-cache.yml` builds and checks native distributions
for `x86_64-linux`, `aarch64-linux`, and `aarch64-darwin` on relevant
pushes, pull requests, and manual runs. Every job pulls from the public
`cinch` cache. Trusted push/manual jobs publish through the
cache-scoped `CACHIX_AUTH_TOKEN` repository secret; pull requests receive
no write token. A missing token fails trusted jobs instead of silently
skipping the compiler build. No repository variable is required.

The flake advertises the cache and public signing key. Accept its config
with `--accept-flake-config`, or run `cachix use cinch` once. The devenv
configuration also pulls from and pushes to `cinch`; provide a personal
cache-scoped token through `CACHIX_AUTH_TOKEN` to publish local builds.
Never put a token in the repository.

Ordinary builds produce 14-day Actions artifacts without creating releases.
The separate `Publish compiler nightly` workflow runs at 02:23 UTC. It
promotes the latest successful main `Compiler distributions` run that still
has all three platform artifacts, without starting new compiler jobs or
requesting macOS runners. It verifies binary checksums, Stage 3 receipts,
the source revision, and platform names, retaining each compiler-source hash
(bundles include generated host-specific source).
All distributions must come from the same run. Missing or expired artifact
sets are skipped during automatic selection; invalid downloaded contents
fail publication. No complete successful build means publication fails.

Run `Publish compiler nightly` manually on `main` with `build_run_id` to
promote a particular successful main build, or leave it empty for automatic
selection. `Compiler distributions` manual runs now only build artifacts;
the former `publish_nightly` input has moved to this separate workflow.
Releases carry native Stage 3 binaries, SHA-256 sidecars, and per-platform
metadata. A draft keeps incomplete uploads off the public release list.
The tag and title use the selected build's original UTC creation date,
revision, and run ID, so retries after midnight resume the same release.
Already complete public releases are left unchanged.

For read-only preparation locally (a new output directory is required):

```sh
GH_REPO=iand675/cinch cargo run --release --offline \
  --manifest-path tools/cinch-bootstrap/Cargo.toml --bin cinch-nightly -- \
  publish --run-id BUILD_RUN_ID
```

Only `--publish` enables release creation and upload. The tool requires an
authenticated `gh` CLI with Actions read access; publication additionally
requires contents write access.

See [nightly instructions](../nightly-release.md) for binary verification
and usage. The release executables run without Nix. Linux packaging checks
for an ELF interpreter and relinks the checked Stage 3 objects statically
when needed; macOS allows only system-library dependencies. The
website's downloads page reads completed GitHub nightlies at build time
and refreshes them in the browser; it does not need a redeploy for each
new release.

By hand, from a checkout that has the pinned revisions
(`git fetch origin <revision>` in a shallow clone):

```sh
nix build --impure -f tooling/nix/local.nix ladder | cachix push cinch
```

`local.nix` reads the pinned revisions from the checkout's own git objects.
The flake fetches them from GitHub by revision. Both produce the same
derivations, because a fetched tree is content addressed, so a cache filled
by one serves the other.

## What the driver needs from Nix

A sandboxed build has no git history and should not repeat a cargo build
because a file in `tooling/` changed. `cinch-bootstrap` reads two
variables for that:

- `CINCH_SOURCE_ARCHIVES`: a directory of `<revision>.tar` files, used
  instead of `git archive`. The extracted tree is still checked against the
  pinned source hash.
- `CINCH_PREBUILT_COMPILERS`: a directory of `<source_sha256>/cinch` (or
  legacy `<revision>/cinch`) executables, used instead of the cargo build of
  that pin. Keying by `source_sha256` keeps a patched stage-0 seed distinct
  from an unpatched library provider at the same commit. Whoever sets it
  vouches for the binary; unset, the driver builds from the snapshot as
  before.

The bootstrap library embeds the audited runtime source manifest. Native-tool
derivations therefore retain that manifest and the runtime source/Cargo inputs,
not just `tools/cinch-bootstrap`. A pinned compiler that declares the bootstrap
path dependency also carries the crate in its source archive and installed build
tree.

The ladder retains the complete canonical native input closure used by runtime
admission, including the prelude and grammar inputs. This broadens its cache key:
dropping those inputs to preserve an older, narrower key would prevent binding
the selected runtime to the compiler's captured sources. Cargo target trees are
not source inputs.
