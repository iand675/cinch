# Cinch nightly compiler

## Quick install (recommended)

On Apple Silicon macOS or Linux (x86-64 / ARM64), run:

```sh
curl --proto '=https' --tlsv1.2 -fsSL https://cinch.systems/install.sh | sh
```

This detects your platform, downloads the latest checked Stage 3 nightly,
verifies its SHA-256 checksum, installs `cinch` into `~/.local/bin/cinch`,
and runs a self-check. Downloading from the terminal also avoids macOS
browser quarantine (`com.apple.quarantine`).

Pass `--dir PATH` to choose another install directory or `--tag TAG` to pin
a release:

```sh
curl --proto '=https' --tlsv1.2 -fsSL https://cinch.systems/install.sh | sh -s -- --dir /usr/local/bin
```

## Manual download

Download the executable for Linux x86-64, Linux ARM64, or Apple Silicon macOS,
and its matching `.sha256` file. Verify it and make it executable:

```sh
# Linux
sha256sum -c cinch-x86_64-linux.sha256
chmod +x cinch-x86_64-linux

# macOS (clear browser quarantine if downloaded via a web browser)
shasum -a 256 -c cinch-aarch64-darwin.sha256
xattr -d com.apple.quarantine cinch-aarch64-darwin
chmod +x cinch-aarch64-darwin
```

The download is the native Stage 3 compiler. Linux binaries are statically
linked; macOS binaries use only system libraries. Nix is not needed to run
them. The build metadata records the source revision and binary hash.

## Usage

Check a source file, or emit LLVM IR:

```sh
cinch --check Main.cinch check
cinch --emit-ir-only Main.cinch program.ll
```

If running a manually downloaded binary directly, substitute
`./cinch-x86_64-linux` or `./cinch-aarch64-darwin`. The current Stage 3
command line takes explicit output paths. A named refusal exits with code 4
and writes `check.diagnostics`. Invoking it without arguments exits with
code 1. Linking generated programs additionally needs a compatible Clang
toolchain (LLVM 20 is the version used by CI).

Every release passes the bootstrap fixed point, stage smoke programs,
interface consumption and changed-source checks. CI also tests the exact
published executable outside the build tree: it must emit the same IR as
the checked Stage 3 and give a named refusal for invalid source.
