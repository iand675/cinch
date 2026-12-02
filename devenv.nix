{ pkgs, lib, ... }:

let
  npmRegistry = "https://registry.npmjs.org/";
  cinchGfxGen = pkgs.rustPlatform.buildRustPackage {
    pname = "cinch-gfx-gen";
    version = "0.1.0";
    src = ./tools/gfx-gen;
    cargoLock.lockFile = ./tools/gfx-gen/Cargo.lock;
  };
  vkXmlPath = "${pkgs.vulkan-headers}/share/vulkan/registry/vk.xml";
  glHeaderPath =
    if pkgs.stdenv.isLinux
    then "${pkgs.libGL.dev}/include/GL/glcorearb.h"
    else "/usr/include/GL/glcorearb.h";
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

  # LLVM backend + Khronos registry headers + Rust cinch-gfx-gen package generator.
  packages = [
    pkgs.clang
    pkgs.llvm
    pkgs.llvmPackages.bintools
    pkgs.tree-sitter
    pkgs.prek
    pkgs.vulkan-headers
    pkgs.vulkan-loader
    cinchGfxGen
  ] ++ lib.optionals pkgs.stdenv.isLinux [
    pkgs.libGL
    pkgs.libGL.dev
    pkgs.SDL2
  ];

  env.SAFELANG_CLANG = "${pkgs.clang}/bin/clang";
  env.CINCH_CLANG = "${pkgs.clang}/bin/clang";
  env.CINCH_VK_XML = vkXmlPath;
  env.CINCH_GL_HEADER = glHeaderPath;
  # npm lets inherited environment settings override the project .npmrc.
  env.NPM_CONFIG_REGISTRY = npmRegistry;
  env.npm_config_registry = npmRegistry;

  scripts.safelang = {
    exec = ''
      cargo run --manifest-path "$DEVENV_ROOT/seed/Cargo.toml" --quiet -- "$@"
    '';
    description = "Run the SafeLang bootstrap compiler";
  };

  scripts.cinch-gen-vulkan = {
    exec = ''
      exec ${cinchGfxGen}/bin/cinch-gfx-gen vulkan --vk-xml "$CINCH_VK_XML" --out "$DEVENV_ROOT/packages/vulkan" "$@"
    '';
    description = "Regenerate packages/vulkan (cinch/vulkan) from Nix-pinned Khronos vk.xml";
  };

  scripts.cinch-gen-opengl = {
    exec = ''
      exec ${cinchGfxGen}/bin/cinch-gfx-gen opengl --gl-header "$CINCH_GL_HEADER" --out "$DEVENV_ROOT/packages/opengl" "$@"
    '';
    description = "Regenerate packages/opengl (cinch/opengl) from Nix-pinned Khronos glcorearb.h";
  };

  scripts.cinch-gen-gfx = {
    exec = ''
      exec ${cinchGfxGen}/bin/cinch-gfx-gen all --vk-xml "$CINCH_VK_XML" --gl-header "$CINCH_GL_HEADER" --out-root "$DEVENV_ROOT/packages" "$@"
    '';
    description = "Regenerate both cinch/vulkan and cinch/opengl packages from Nix-pinned Khronos registries";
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
    echo "devenv: rust $(rustc --version | cut -d' ' -f2), $($SAFELANG_CLANG --version | head -n1), cinch-gfx-gen ready (cinch-gen-gfx / cinch-gen-vulkan / cinch-gen-opengl)"
  '';
}
