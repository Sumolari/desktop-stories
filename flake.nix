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
          da-cli = pkgs.writeShellScriptBin "da-cli" ''
            : "''${PROJECT_ROOT:?enter the development shell from the project root}"
            exec cargo run --quiet --release --manifest-path "$PROJECT_ROOT/Cargo.toml" --package da-cli -- "$@"
          '';
          # Builds the web front end into web/pkg. `da-web serve` then serves the web
          # folder at http://localhost:8000 (browsers do not load WebAssembly from file://).
          da-web = pkgs.writeShellScriptBin "da-web" ''
            : "''${PROJECT_ROOT:?enter the development shell from the project root}"
            set -e
            cargo build --quiet --release --manifest-path "$PROJECT_ROOT/Cargo.toml" \
              --package da-web --target wasm32-unknown-unknown
            wasm-bindgen --target web --no-typescript --out-dir "$PROJECT_ROOT/web/pkg" \
              "$PROJECT_ROOT/target/wasm32-unknown-unknown/release/da_web.wasm"
            if [ "''${1:-}" = serve ]; then
              exec ${pkgs.miniserve}/bin/miniserve --interfaces 127.0.0.1 --port 8000 \
                --index index.html "$PROJECT_ROOT/web"
            fi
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
              # Encodes the videos of `da-cli render` (AV1 with SVT-AV1).
              pkgs.ffmpeg
              # Makes the JavaScript side of the web front end. Its version must be the
              # same as the `wasm-bindgen` crate version in `crates/da-web/Cargo.toml`.
              pkgs.wasm-bindgen-cli_0_2_130
              da-cli
              da-web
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
