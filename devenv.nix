{ pkgs, config, ... }:

let
  npmRegistry = "https://registry.npmjs.org/";
  tooling = import ./tooling/nix { inherit pkgs; src = ./.; };
in
{
  cachix.pull = [ "cinch" ];
  cachix.push = "cinch";

  # Rust toolchain for the compiler in compiler/.
  languages.rust = {
    enable = true;
    # Use the stable channel from nixpkgs; components stay minimal.
  };

  # Astro toolchain for the documentation site in website/.
  languages.javascript = {
    enable = true;
    npm.enable = true;
  };

  # LLVM backend: the compiler emits LLVM IR text and drives clang for
  # codegen and linking. Keep the LLVM version pinned by nixpkgs so the
  # IR we emit is validated by a known toolchain.
  packages = [
    pkgs.clang
    pkgs.llvm
    pkgs.llvmPackages.bintools
    pkgs.tree-sitter
    pkgs.prek
    tooling.cinch-bootstrap-tools
    tooling.cinch-gates-bench
    tooling.cinch-tooling
    tooling.cinch-stdlib-bench
    tooling.cinch-malleable
    tooling.cinch-unicode-tools
    tooling.cinch-base32-bench
  ];

  env.SAFELANG_CLANG = "${pkgs.clang}/bin/clang";
  env.CINCH_CLANG = "${pkgs.clang}/bin/clang";
  env.CINCH_BOOTSTRAP_BIN = "${tooling.cinch-bootstrap-tools}/bin/cinch-bootstrap";
  env.CINCH_SHARD_IR_BIN = "${tooling.cinch-bootstrap-tools}/bin/cinch-shard-ir";
  env.CINCH_STAGE_TARGETS_BIN = "${tooling.cinch-bootstrap-tools}/bin/cinch-stage-targets";
  env.CINCH_MALLEABLE_BIN = "${tooling.cinch-malleable}/bin/cinch-malleable";
  env.CINCH_MALLEABLE_ROOT = config.env.DEVENV_ROOT;
  env.CINCH_ROOT = config.env.DEVENV_ROOT;
  # npm lets inherited environment settings override the project .npmrc.
  env.NPM_CONFIG_REGISTRY = npmRegistry;
  env.npm_config_registry = npmRegistry;

  scripts.safelang = {
    exec = ''
      cargo run --manifest-path "$DEVENV_ROOT/seed/Cargo.toml" --quiet -- "$@"
    '';
    description = "Run the SafeLang bootstrap compiler";
  };

  scripts.docs = {
    exec = ''
      cd "$DEVENV_ROOT/website"
      [ -d node_modules ] || npm ci || exit $?
      exec npm run dev -- --port "''${PORT:-4321}"
    '';
    description = "Serve the Astro documentation site";
  };

  scripts.docs-build = {
    exec = ''
      cd "$DEVENV_ROOT/website"
      [ -d node_modules ] || npm ci || exit $?
      exec npm run build
    '';
    description = "Build the static documentation site into website/dist";
  };

  scripts.safelang-test = {
    exec = ''
      cargo test --manifest-path "$DEVENV_ROOT/seed/Cargo.toml" --quiet
    '';
    description = "Run the SafeLang compiler test suites";
  };

  enterShell = ''
    if git -C "$DEVENV_ROOT" rev-parse --git-dir >/dev/null 2>&1; then
      prek -C "$DEVENV_ROOT" install --allow-missing-config
    fi
    echo "devenv: rust $(rustc --version | cut -d' ' -f2), $($SAFELANG_CLANG --version | head -n1)"
  '';
}
