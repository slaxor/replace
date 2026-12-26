{
  description = "Search and replace that keeps naming styles";
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };
  outputs =
    { nixpkgs, rust-overlay, ... }:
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
      # The binary of one member of the workspace
      build =
        pkgs: member: attrs:
        pkgs.rustPlatform.buildRustPackage (
          {
            version = cargoToml.workspace.package.version;
            src = ./.;
            cargoLock = {
              lockFile = ./Cargo.lock;
              outputHashes = builtins.fromJSON (builtins.readFile ./outputHashes.json);
            };
            cargoBuildFlags = [ "--package=${member}" ];
            cargoTestFlags = [ "--package=${member}" ];
          }
          // attrs
        );
      # What sv-gui loads when it starts
      guiLibs =
        pkgs: with pkgs; [
          wayland
          libxkbcommon
          libx11
          libxcursor
          libxi
          libxrandr
        ];
    in
    {
      packages = forAllSystems (
        pkgs:
        {
          default = build pkgs "replace-cli" {
            pname = "sv";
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
        }
        // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          gui = build pkgs "replace-gui" {
            pname = "sv-gui";
            postInstall = ''
              install -Dm644 packaging/sv-gui.desktop -t "$out/share/applications"
              install -Dm644 packaging/icon.svg "$out/share/icons/hicolor/scalable/apps/sv-gui.svg"
            '';
            postFixup = ''
              patchelf --add-rpath ${pkgs.lib.makeLibraryPath (guiLibs pkgs)} "$out/bin/sv-gui"
            '';
            meta.mainProgram = "sv-gui";
          };
        }
      );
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
                "aarch64-unknown-linux-gnu"
                "x86_64-pc-windows-gnu"
              ];
            })
            pkgs.just
            pkgs.jq
            pkgs.cargo-nextest
          ];
          releaseTools = [
            pkgs.cargo-zigbuild
            pkgs.help2man
            pkgs.nfpm
            pkgs.nsis
            pkgs.zip
            pkgs.curl
            pkgs.gh
          ];
          libraryPath = pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isLinux (
            pkgs.lib.makeLibraryPath (guiLibs pkgs)
          );
        in
        {
          default = pkgs.mkShell {
            packages = tools;
            LD_LIBRARY_PATH = libraryPath;
          };
          ci = pkgs.mkShell { packages = tools ++ releaseTools; };
        }
      );
    };
}
