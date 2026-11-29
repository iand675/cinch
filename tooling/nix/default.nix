# The bootstrap ladder as cacheable Nix outputs.
#
#   seed-compiler      the pinned Rust seed (compiler/pins/stage0.lock.json)
#   provider-compiler  the pinned library producer (compiler/pins/library-provider.lock.json)
#   pins               stage0, both source snapshots and the library object:
#                      everything the pins determine, nothing the sources do
#   ladder             pins plus stages 1 to 3, built and checked by
#                      `tooling/bootstrap.py check` (fixed point, smokes,
#                      interface consumer, changed source)
#
# The split follows what invalidates what. The two cargo release builds are
# keyed by a pinned revision and the Rust toolchain alone, so they survive
# every commit that does not move a pin. `pins` adds the tooling that drives
# them. `ladder` is keyed by the compiler sources, so it is the per-commit
# output a binary cache serves to the next session.
#
# `ladder` builds with CINCH_BOOTSTRAP_BUILD set to its own output path:
# stage 2 and 3 receipts cover `objects.json`, which names the library object
# by absolute path, so the tree is only valid where it was built. Use it in
# place (CINCH_BOOTSTRAP_BUILD=<store path>); it is read-only, so it serves
# test runs, not rebuilds. `pins` can be copied: `tooling/bootstrap.py
# hydrate --from <store path>` puts it in a writable build tree. The seed in
# it still reads its runtime from the `seed-compiler` store path it was
# compiled in, which is part of the closure.
{ pkgs
  # The repository root, as a path.
, src
  # A fileset to intersect every source selection with, or null. A build
  # from a working checkout passes its tracked files here.
, tracked ? null
  # The repository the pinned revisions are fetched from. A pure evaluation
  # may fetch by revision alone, so no hash is recorded here: the bootstrap
  # checks each snapshot against the pinned source hash.
, repository ? "https://github.com/iand675/cinch.git"
, fetchPinned ? (rev: builtins.fetchGit { url = repository; inherit rev; allRefs = true; })
, llvmPackages ? pkgs.llvmPackages_20
, jobs ? 4
}:

let
  inherit (pkgs) lib;
  select = files:
    let chosen = lib.fileset.unions files; in
    lib.fileset.toSource {
      root = src;
      fileset = if tracked == null then chosen else lib.fileset.intersection tracked chosen;
    };
  readLock = path: builtins.fromJSON (builtins.readFile (src + path));
  seedLock = readLock "/compiler/pins/stage0.lock.json";
  providerLock = readLock "/compiler/pins/library-provider.lock.json";

  # One release build of a pinned revision's compiler. Nothing from the
  # current tree enters it.
  #
  # The driver finds its runtime sources where it was compiled
  # (`env!("CARGO_MANIFEST_DIR")/runtime`) and links the release archive it
  # finds there, rebuilding it when a source is newer. A binary compiled in
  # the sandbox's build directory would look for a path that is gone by the
  # time anything runs it. So the sources are copied into the output and the
  # compiler and its runtime archive are built there: the path the binary
  # remembers is its own store path, which a consumer's closure carries, and
  # the archive is already as new as its sources.
  pinnedCompiler = name: lock:
    let
      tree = fetchPinned lock.revision;
      seedDir = if builtins.pathExists (tree + "/seed/Cargo.toml") then "seed" else "compiler";
    in
    pkgs.rustPlatform.buildRustPackage {
      pname = "cinch-${name}";
      version = builtins.substring 0 12 lock.revision;
      src = tree;
      sourceRoot = "source/${seedDir}";
      cargoLock.lockFile = tree + "/${seedDir}/Cargo.lock";
      nativeBuildInputs = [ pkgs.tree-sitter pkgs.nodejs pkgs.patch ];
      postUnpack = ''
        chmod -R u+w source
        ${lib.optionalString (lock ? patch) ''
          patch --batch -p1 -d source -i ${src + "/${lock.patch}"}
        ''}
      '';
      buildPhase = ''
        runHook preBuild
        mkdir -p $out/src/tooling
        cp -r ../${seedDir} $out/src/${seedDir}
        cp -r ../tooling/tree-sitter-cinch $out/src/tooling/tree-sitter-cinch
        # The vendoring configuration was written for the unpacked tree, and
        # Cargo looks for it upward from the directory it runs in.
        vendored=$(grep -rls vendored-sources "$NIX_BUILD_TOP"/.cargo "$NIX_BUILD_TOP"/source/.cargo .cargo ''${CARGO_HOME:-} 2>/dev/null | head -1)
        cd $out/src/${seedDir}
        cargo build --config "$vendored" --release --frozen --bin cinch --target-dir $TMPDIR/target -j $NIX_BUILD_CORES
        cargo build --config "$vendored" --release --frozen --manifest-path runtime/Cargo.toml --target-dir runtime/target
        runHook postBuild
      '';
      installPhase = ''
        runHook preInstall
        mkdir -p $out/bin
        cp $TMPDIR/target/release/cinch $out/bin/cinch
        find runtime/target -mindepth 1 -maxdepth 1 ! -name release -exec rm -rf {} +
        find runtime/target/release -mindepth 1 -maxdepth 1 ! -name libcinchruntime.a -exec rm -rf {} +
        runHook postInstall
      '';
      doCheck = false;
      dontStrip = true;
      dontPatchShebangs = true;
    };

  seed-compiler = pinnedCompiler "seed" seedLock;
  provider-compiler = pinnedCompiler "provider" providerLock;

  # `git archive REV compiler tooling/tree-sitter-cinch/...` without git.
  archive = lock: pkgs.runCommand "cinch-source-${builtins.substring 0 12 lock.revision}.tar" { } ''
    cd ${fetchPinned lock.revision}
    # The store may hard-link identical files; the driver admits only plain
    # files and directories, so archive each one whole.
    tar --hard-dereference --sort=name --mtime=@1 --owner=0 --group=0 --numeric-owner -cf $out \
      $(if [ -f seed/Cargo.toml ]; then echo seed; else echo compiler; fi) \
      $(for f in grammar.js tree-sitter.json src/scanner.c Cargo.toml bindings/rust/build.rs bindings/rust/lib.rs; do
        [ -e tooling/tree-sitter-cinch/$f ] && echo tooling/tree-sitter-cinch/$f; done)
  '';

  archives = pkgs.linkFarm "cinch-source-archives" (
    [ { name = "${seedLock.revision}.tar"; path = archive seedLock; } ]
    ++ lib.optional (providerLock.revision != seedLock.revision)
      { name = "${providerLock.revision}.tar"; path = archive providerLock; }
  );
  prebuilt = pkgs.linkFarm "cinch-prebuilt-compilers" (
    [ { name = "${seedLock.source_sha256}/cinch"; path = "${seed-compiler}/bin/cinch"; } ]
    ++ lib.optional (providerLock.source_sha256 != seedLock.source_sha256)
      { name = "${providerLock.source_sha256}/cinch"; path = "${provider-compiler}/bin/cinch"; }
  );

  tools = [
    pkgs.python3 pkgs.cargo pkgs.rustc pkgs.patch pkgs.gnutar
    llvmPackages.clang llvmPackages.llvm llvmPackages.bintools
  ];

  environment = ''
    export HOME=$TMPDIR/home; mkdir -p $HOME
    export CINCH_CLANG=${llvmPackages.clang}/bin/clang
    export CINCH_SOURCE_ARCHIVES=${archives}
    export CINCH_PREBUILT_COMPILERS=${prebuilt}
    export CINCH_BUILD_SLOTS=1 CINCH_BUILD_SLOTS_DIR=$TMPDIR/slots
    export CINCH_CARGO_JOBS=${toString jobs}
    export CARGO_NET_OFFLINE=true
    export PYTHONDONTWRITEBYTECODE=1
  '';

  # Only what the pins and their driver read.
  pinSourceFiles = [
    (src + "/tooling/bootstrap.py") (src + "/tooling/bootstrap_objects.py")
    (src + "/tooling/bootstrap_interfaces.py") (src + "/tooling/build_slots.py")
    (src + "/tooling/pack_interfaces.py")
    (src + "/tooling/pgo.py") (src + "/tooling/shard_ir.py")
    (src + "/compiler/pins/stage0.lock.json") (src + "/compiler/pins/library-provider.lock.json")
    (src + "/compiler/pins/library-object-roots.json") (src + "/compiler/seed")
    (src + "/compiler/Cinch.RuntimeAbi.cinch")
  ];
  pinSources = select pinSourceFiles;

  pins = pkgs.stdenv.mkDerivation {
    pname = "cinch-bootstrap-pins";
    version = "${builtins.substring 0 8 seedLock.revision}-${builtins.substring 0 8 providerLock.revision}";
    src = pinSources;
    nativeBuildInputs = tools;
    postPatch = "patchShebangs tooling";
    dontConfigure = true;
    dontFixup = true;
    buildPhase = ''
      ${environment}
      export CINCH_BOOTSTRAP_BUILD=$out
      python3 tooling/bootstrap.py pins --no-pgo -j ${toString jobs}
    '';
    installPhase = ''
      rm -rf $out/cargo $out/library-cargo $out/library-runtime $out/.lock
    '';
  };

  # Only what `bootstrap.py check` reads from the tree, so docs, repros,
  # editor grammars, and unrelated prelude modules do not invalidate Cachix.
  ladderSources = select (pinSourceFiles ++ [
    (src + "/tooling/stdlib_closure.py")
    (lib.fileset.fileFilter
      (file: lib.hasPrefix "Cinch." file.name && file.hasExt "cinch")
      (src + "/compiler"))
    (src + "/compiler/programs/Run.Pipeline.cinch")
    (src + "/seed/prelude/cinch-base.cinchpkg")
    (src + "/seed/prelude/Text/Args.cinch")
    (src + "/seed/prelude/Text/Lex.cinch")
    (src + "/seed/prelude/Text/Scan.cinch")
    (src + "/seed/prelude/Text/Parse.cinch")
    (src + "/seed/prelude/Text/Json.cinch")
    (src + "/seed/prelude/Text/Builder.cinch")
    (src + "/seed/prelude/Text/StringBuilder.cinch")
    (src + "/seed/prelude/Text/Fnv.cinch")
    (src + "/seed/prelude/Data/Array.cinch")
    (src + "/seed/prelude/Data/Bytes/Word.cinch")
    (src + "/seed/prelude/Effect/Benchmark.cinch")
    (src + "/examples/compiler/fib.cinch")
  ]);

  ladder = pkgs.stdenv.mkDerivation {
    pname = "cinch-bootstrap-ladder";
    version = "0";
    src = ladderSources;
    nativeBuildInputs = tools;
    # The seed runs tooling/shard_ir.py as its clang, by its shebang, and
    # the sandbox has no /usr/bin/env.
    postPatch = "patchShebangs tooling";
    dontConfigure = true;
    dontFixup = true;
    buildPhase = ''
      ${environment}
      export CINCH_BOOTSTRAP_BUILD=$out
      mkdir -p $out
      python3 tooling/bootstrap.py hydrate --from ${pins}
      python3 tooling/bootstrap.py check -j ${toString jobs}
    '';
    installPhase = ''
      rm -rf $out/cargo $out/library-cargo $out/library-runtime $out/.lock \
        $out/smoke $out/changed-source $out/shards
      ln -s stage3/cinch $out/cinch
    '';
  };
in
{
  inherit seed-compiler provider-compiler pins ladder;
}
