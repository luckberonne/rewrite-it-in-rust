{
  description = "cargo-riir: decide, plan and check a migration to Rust";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
    in
    {
      packages = forAll (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "cargo-riir";
          inherit version;
          src = pkgs.lib.cleanSource ./.;
          cargoLock.lockFile = ./Cargo.lock;
          # The workspace also holds the site generator, which is not part of the tool.
          cargoBuildFlags = [
            "--package"
            "cargo-riir"
          ];
          # The tests run the binary against other programs (python3, a C compiler)
          # that the build sandbox does not have; CI runs them.
          doCheck = false;
          meta = {
            description = "Scan, plan, diff and audit a migration to Rust";
            homepage = "https://github.com/luckberonne/rewrite-it-in-rust";
            license = pkgs.lib.licenses.mit;
            mainProgram = "cargo-riir";
          };
        };
      });

      apps = forAll (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.default}/bin/cargo-riir";
        };
      });
    };
}
