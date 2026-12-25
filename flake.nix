{
  description = "Search and replace that keeps naming styles";
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Only for its scripts: versions and releases
    wimp = {
      url = "github:slaxor/wimp";
      flake = false;
    };
  };
  outputs =
    {
      nixpkgs,
      rust-overlay,
      wimp,
      ...
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            }
          )
        );
      cargoToml = fromTOML (builtins.readFile ./Cargo.toml);
    in
    {
      packages = forAllSystems (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "sv";
          version = cargoToml.workspace.package.version;
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          nativeBuildInputs = [
            pkgs.help2man
            pkgs.installShellFiles
          ];
          postInstall = ''
            help2man --no-info --name "replace text in files" --output sv.1 "$out/bin/sv"
            installManPage sv.1
          '';
          meta.mainProgram = "sv";
        };
      });
      devShells = forAllSystems (
        pkgs:
        let
          tools = [
            (pkgs.rust-bin.stable.latest.default.override {
              extensions = [
                "rust-src"
                "rust-analyzer"
              ];
              targets = [
                "x86_64-unknown-linux-musl"
                "aarch64-unknown-linux-musl"
              ];
            })
            pkgs.just
            pkgs.cargo-nextest
          ];
          releaseTools = [
            pkgs.cargo-zigbuild
            pkgs.help2man
            pkgs.curl
            pkgs.jq
            pkgs.gh
          ];
        in
        {
          default = pkgs.mkShell {
            packages = tools;
            WIMP = "${wimp}";
          };
          ci = pkgs.mkShell {
            packages = tools ++ releaseTools;
            WIMP = "${wimp}";
          };
        }
      );
    };
}
