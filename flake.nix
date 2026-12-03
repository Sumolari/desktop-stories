{
  description = "Reimplementation of the Desktop Adventures engine";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      systems = [
        "aarch64-darwin"
        "x86_64-darwin"
        "aarch64-linux"
        "x86_64-linux"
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
    in
    {
      devShells = forAllSystems (
        pkgs:
        let
          # Builds the current source before each run, so the command is never out of date.
          da-tool = pkgs.writeShellScriptBin "da-tool" ''
            : "''${PROJECT_ROOT:?enter the development shell from the project root}"
            exec cargo run --quiet --release --manifest-path "$PROJECT_ROOT/Cargo.toml" --package da-tool -- "$@"
          '';
        in
        {
          default = pkgs.mkShell {
            packages = [
              (pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml)
              pkgs.pkg-config
              pkgs.sdl3
              pkgs.lefthook
              pkgs.cocogitto
              # Encodes the replay videos of `da-tool play` (AV1 with SVT-AV1).
              pkgs.ffmpeg
              da-tool
            ];
            shellHook = ''
              export PROJECT_ROOT="$PWD"
              lefthook install
            '';
          };
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
