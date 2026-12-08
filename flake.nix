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
          # folder on port 8000 of all network interfaces, also for other devices of the
          # local network (browsers do not load WebAssembly from file://). Some browsers give
          # gamepads only to secure pages: http://localhost is one, a LAN address is not.
          #
          # `da-web serve [DAW EXE]` also serves the game files, so that the page loads them
          # and the player does not choose them: the two files given, or else the files in
          # binary/ (desktop.daw or desktop.da_, deskadv.exe or deskadv.ex_). It links them
          # into web/game/, with the sound, music and help files of the folder of the data
          # file (*.wav, *.wa_, *.mid, *.mi_, *.hlp, *.hl_), in lowercase. All devices that
          # can open the page can then download them.
          # The server tells browsers not to keep the files (`Cache-Control: no-store`), so that
          # a reload after a new build always loads the new WebAssembly.
          da-web = pkgs.writeShellScriptBin "da-web" ''
            : "''${PROJECT_ROOT:?enter the development shell from the project root}"
            set -e
            cargo build --quiet --release --manifest-path "$PROJECT_ROOT/Cargo.toml" \
              --package da-web --target wasm32-unknown-unknown
            wasm-bindgen --target web --no-typescript --out-dir "$PROJECT_ROOT/web/pkg" \
              "$PROJECT_ROOT/target/wasm32-unknown-unknown/release/da_web.wasm"
            if [ "''${1:-}" = serve ]; then
              first_file() {
                for name in "$@"; do
                  if [ -f "$PROJECT_ROOT/binary/$name" ]; then
                    echo "$PROJECT_ROOT/binary/$name"
                    return
                  fi
                done
              }
              daw="''${2:-$(first_file desktop.daw DESKTOP.DAW desktop.da_ DESKTOP.DA_)}"
              exe="''${3:-$(first_file deskadv.exe DESKADV.EXE deskadv.ex_ DESKADV.EX_)}"
              game="$PROJECT_ROOT/web/game"
              rm -rf "$game"
              if [ -f "$daw" ] && [ -f "$exe" ]; then
                mkdir "$game"
                ln -s "$(realpath "$daw")" "$game/desktop.daw"
                ln -s "$(realpath "$exe")" "$game/deskadv.exe"
                for sound in "$(dirname "$daw")"/*; do
                  name="$(basename "$sound" | tr "[:upper:]" "[:lower:]")"
                  case "$name" in
                    *.wav|*.wa_|*.mid|*.mi_|*.hlp|*.hl_) ln -s "$(realpath "$sound")" "$game/$name" ;;
                  esac
                done
                echo "da-web: the page loads $exe, $daw and the sound and help files of its folder"
              else
                echo "da-web: no game files; the page asks for them"
              fi
              exec ${pkgs.miniserve}/bin/miniserve --interfaces 0.0.0.0 --interfaces :: --port 8000 \
                --header "Cache-Control:no-store" --index index.html "$PROJECT_ROOT/web"
            fi
          '';
          # Runs and controls the original game in QEMU (tools/qemu/README.md):
          # `da-qemu start` starts the machine, the other subcommands go to ctl.sh.
          da-qemu = pkgs.writeShellScriptBin "da-qemu" ''
            : "''${PROJECT_ROOT:?enter the development shell from the project root}"
            if [ "''${1:-}" = start ]; then
              shift
              exec "$PROJECT_ROOT/tools/qemu/run.sh" "$@"
            fi
            exec "$PROJECT_ROOT/tools/qemu/ctl.sh" "$@"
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
              # Run the original game in Windows for Workgroups 3.11, to compare it with
              # the engine. Windows and the game are not in the repository. QEMU runs
              # without a window and takes keys, mouse moves and screen captures through
              # its control socket (socat connects to it).
              pkgs.dosbox-x
              pkgs.qemu
              pkgs.socat
              da-cli
              da-web
              da-qemu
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
