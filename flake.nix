{
  description = "Cinch: the bootstrap ladder as cacheable outputs";

  nixConfig = {
    extra-substituters = [ "https://cinch.cachix.org" ];
    extra-trusted-public-keys = [ "cinch.cachix.org-1:XHvabr/CyPVM5udysOe7CNfkqfaExPWQPUiICjI7Bdk=" ];
  };

  # flake.lock holds the same nixpkgs revision as devenv.lock, so both entry
  # points build with one toolchain. Move them together.
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ];
      each = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = each (pkgs:
        let ladder = import ./tooling/nix { inherit pkgs; src = ./.; }; in
        {
          cinch-bootstrap-tools = ladder.cinch-bootstrap-tools;
          cinch-gates-bench = ladder.cinch-gates-bench;
          cinch-tooling = ladder.cinch-tooling;
          cinch-stdlib-bench = ladder.cinch-stdlib-bench;
          cinch-malleable = ladder.cinch-malleable;
          cinch-unicode-tools = ladder.cinch-unicode-tools;
          cinch-base32-bench = ladder.cinch-base32-bench;
          cinch-seed = ladder.seed-compiler;
          cinch-provider = ladder.provider-compiler;
          cinch-pins = ladder.pins;
          cinch-ladder = ladder.ladder;
          default = ladder.ladder;
        });
    };
}
