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
          # Builds the web front end into web/pkg, two times: web/pkg/simd/ with WebAssembly
          # SIMD (simd128) and web/pkg/base/ without it. The page loads the SIMD build when
          # the browser has WebAssembly SIMD, else the base build (web/app/wasm.js).
          # Each build has its cargo target folder (target/web-simd, target/web-base), so
          # that the two RUSTFLAGS values do not make cargo build again each time.
          # wasm-opt -Oz then makes each WebAssembly file smaller. Its --enable flags are the
          # features of the rustc wasm32-unknown-unknown target
          # (`rustc --print cfg --target wasm32-unknown-unknown`), with simd for the SIMD build.
          #
          # `da-web` alone is the release build. `da-web serve` builds with the feature
          # `dev-tools` of da-web (only then does `?debug` turn debug mode on), then serves the web
          # folder on port 8000 of all network interfaces, also for other devices of the
          # local network (browsers do not load WebAssembly from file://). Some browsers give
          # gamepads only to secure pages: http://localhost is one, a LAN address is not.
          #
          # `da-web serve [FOLDER]` also serves the game files, so that the page loads them
          # and the player does not choose them: the files of the folder given, or else of the
          # folder "Desktop Adventures - ES" of binary/. It links the game data and the program
          # into web/game/ (desktop.daw or desktop.da_ with deskadv.exe or deskadv.ex_, or
          # yodesk.dta with yodesk.exe), with the sound, music and help files of the folder and
          # of its subfolder of sounds (*.wav, *.wa_, *.mid, *.mi_, *.hlp, *.hl_, and the driver
          # files msadlib.drv and sb16.vxd, also packed, when they are there), in lowercase. All
          # devices that can open the page can then download them.
          # The server tells browsers not to keep the files (`Cache-Control: no-store`), so that
          # a reload after a new build always loads the new WebAssembly.
          da-web = pkgs.writeShellScriptBin "da-web" ''
            : "''${PROJECT_ROOT:?enter the development shell from the project root}"
            set -e
            pkg="$PROJECT_ROOT/web/pkg"
            rm -rf "$pkg"
            features=""
            if [ "''${1:-}" = serve ]; then features="--features=dev-tools"; fi
            # $1: the build name, $2: the rustc flags, then the wasm-opt flags of the build.
            build_web() {
              name="$1"
              target="$PROJECT_ROOT/target/web-$1"
              # shellcheck disable=SC2086
              RUSTFLAGS="$2" cargo build --quiet --release --manifest-path "$PROJECT_ROOT/Cargo.toml" \
                --package da-web $features --target wasm32-unknown-unknown --target-dir "$target"
              shift 2
              wasm-bindgen --target web --no-typescript --out-dir "$pkg/$name" \
                "$target/wasm32-unknown-unknown/release/da_web.wasm"
              wasm-opt -Oz --enable-bulk-memory --enable-bulk-memory-opt --enable-multivalue \
                --enable-mutable-globals --enable-nontrapping-float-to-int --enable-reference-types \
                --enable-sign-ext "$@" -o "$pkg/$name/da_web_bg.opt.wasm" "$pkg/$name/da_web_bg.wasm"
              mv "$pkg/$name/da_web_bg.opt.wasm" "$pkg/$name/da_web_bg.wasm"
            }
            build_web simd "-C target-feature=+simd128" --enable-simd
            build_web base ""
            ln -sf "$PROJECT_ROOT/crates/da-audio/banks/fluidr3mono-gm-22050-game.sf2pack" "$PROJECT_ROOT/web/pkg/"
            # The fonts of the files screen of the page, with their licences.
            mkdir "$pkg/fonts"
            for font in josefin-sans/JosefinSans-wght jetbrains-mono/JetBrainsMono-wght; do
              ln -s "$PROJECT_ROOT/crates/da-ui-rendering/fonts/$font.ttf" "$pkg/fonts/"
              ln -s "$PROJECT_ROOT/crates/da-ui-rendering/fonts/$(dirname "$font")/OFL.txt" "$pkg/fonts/$(dirname "$font")-OFL.txt"
            done
            if [ "''${1:-}" = serve ]; then
              folder="''${2:-$PROJECT_ROOT/binary/Desktop Adventures - ES}"
              game="$PROJECT_ROOT/web/game"
              rm -rf "$game"
              mkdir "$game"
              # The files of the folder come after those of the subfolders, so they win.
              for file in "$folder"/*/* "$folder"/*; do
                name="$(basename "$file" | tr "[:upper:]" "[:lower:]")"
                case "$name" in
                  desktop.da?) name=desktop.daw ;;
                  deskadv.ex?) name=deskadv.exe ;;
                  yodesk.dt?) name=yodesk.dta ;;
                  yodesk.ex?) name=yodesk.exe ;;
                  *.wav|*.wa_|*.mid|*.mi_|*.hlp|*.hl_|msadlib.dr?|sb16.vx?) ;;
                  *) continue ;;
                esac
                if [ -f "$file" ]; then ln -sf "$(realpath "$file")" "$game/$name"; fi
              done
              echo "da-web: the page loads the game files of $folder; without them, it asks for them"
              # With `?debug`, the page uploads its frame numbers to web/metrics/.
              mkdir -p "$PROJECT_ROOT/web/metrics"
              exec ${pkgs.miniserve}/bin/miniserve --interfaces 0.0.0.0 --interfaces :: --port 8000 \
                --header "Cache-Control:no-store" --index index.html \
                --upload-files /metrics --on-duplicate-files overwrite "$PROJECT_ROOT/web"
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
          # The test coverage of the workspace (tools/coverage/da-coverage.sh).
          da-coverage = pkgs.writeShellScriptBin "da-coverage" ''
            : "''${PROJECT_ROOT:?enter the development shell from the project root}"
            exec "$PROJECT_ROOT/tools/coverage/da-coverage.sh" "$@"
          '';
          # Builds the Apple app (tools/apple/da-apple.sh, apple/README.md).
          da-apple = pkgs.writeShellScriptBin "da-apple" ''
            : "''${PROJECT_ROOT:?enter the development shell from the project root}"
            exec "$PROJECT_ROOT/tools/apple/da-apple.sh" "$@"
          '';
          # The cc and ld wrappers of nixpkgs write their arguments to a response file with
          # bash `printf %q`, which writes a path with letters outside ASCII (such as a disk
          # named "Almacén") as $'\303\251'. clang and ld cannot read that form, so the
          # wrappers give the arguments directly.
          plainLinkerArguments = {
            NIX_CC_USE_RESPONSE_FILE = "0";
            NIX_LD_USE_RESPONSE_FILE = "0";
          };
          # The shell that builds for the Rust target `target` with the packages `mingw` and the C
          # libraries of the package `libraries`.
          windowsShell =
            mingw: target: libraries:
            let
              prefix = mingw.stdenv.cc.targetPrefix;
              name = builtins.replaceStrings [ "-" ] [ "_" ] target;
              cargoName = "CARGO_TARGET_${pkgs.lib.toUpper name}";
              # The build crates give clang another name of the target (aarch64-pc-windows-gnu), with
              # which it does not find its linker. The last --target counts.
              clangTarget = pkgs.lib.optionalString mingw.stdenv.cc.isClang "--target=${mingw.stdenv.hostPlatform.config}";
              # The cmake crate finds windres by the name of the compiler, with "gcc" in it.
              compilers = pkgs.runCommand "${prefix}compilers" { } ''
                mkdir -p $out/bin
                ln -s ${mingw.stdenv.cc}/bin/${prefix}cc $out/bin/${prefix}gcc
                ln -s ${mingw.stdenv.cc}/bin/${prefix}windres $out/bin/${prefix}windres
              '';
            in
            pkgs.mkShell (
              plainLinkerArguments
              // {
                packages = [
                  (pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml)
                  pkgs.cmake
                  pkgs.ninja
                  pkgs.zip
                ];
                depsBuildBuild = [ mingw.stdenv.cc ];
                CARGO_BUILD_TARGET = target;
                "${cargoName}_LINKER" = "${prefix}cc";
                "${cargoName}_RUSTFLAGS" = "-L native=${libraries}/lib";
                "CC_${name}" = "${compilers}/bin/${prefix}gcc";
                "CXX_${name}" = "${prefix}c++";
                "AR_${name}" = "${prefix}ar";
                "CFLAGS_${name}" = clangTarget;
                "CXXFLAGS_${name}" = clangTarget;
                RC = "${prefix}windres";
                WINDRES = "${prefix}windres";
                RCFLAGS = "-I${mingw.windows.mingw_w64_headers}/include";
                WINDOWS_TOOLS_PREFIX = prefix;
                CMAKE_GENERATOR = "Ninja";
                shellHook = ''
                  tools/vendor/wgpu.sh || echo "tools/vendor/wgpu.sh failed: cargo needs vendor/wgpu" >&2
                '';
              }
            );
        in
        {
          default = pkgs.mkShell (
            plainLinkerArguments
            // {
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
                # Makes the WebAssembly of the web front end smaller (wasm-opt).
                pkgs.binaryen
                # Makes the zip file of the web page (tools/web/package.sh).
                pkgs.zip
                # Run the original game in Windows for Workgroups 3.11, to compare it with
                # the engine. Windows and the game are not in the repository. QEMU runs
                # without a window and takes keys, mouse moves and screen captures through
                # its control socket (socat connects to it).
                pkgs.dosbox-x
                pkgs.qemu
                pkgs.socat
                # Runs the web page in real browsers (Chromium, Firefox, WebKit) for checks.
                # PLAYWRIGHT_BROWSERS_PATH (below) points it to the browsers of nixpkgs.
                pkgs.playwright-test
                # Makes the license notices of the Rust crates in the programs
                # (`tools/notices/rust-crates.sh`).
                pkgs.cargo-about
                # Measures which lines the tests run (`cargo llvm-cov`, `da-coverage`).
                pkgs.cargo-llvm-cov
                pkgs.jq
                da-cli
                da-coverage
                da-web
                da-qemu
              ]
              # Makes the Xcode project of the Apple app.
              ++ pkgs.lib.optionals (pkgs.lib.meta.availableOn pkgs.stdenv.hostPlatform pkgs.xcodegen) [
                pkgs.xcodegen
                # Draws the layers of the app icons (tools/icons/da-icons.sh).
                pkgs.resvg
                da-apple
              ];
              PLAYWRIGHT_BROWSERS_PATH = "${pkgs.playwright-driver.browsers}";
              PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS = "true";
              shellHook = ''
                export PROJECT_ROOT="$PWD"
                lefthook install
                tools/vendor/wgpu.sh || echo "tools/vendor/wgpu.sh failed: cargo needs vendor/wgpu" >&2
              '';
            }
          );

          # Build da-viewer for 64-bit Windows with MinGW: `windows` for x86_64 and `windows-arm`
          # for ARM. CMake and Ninja build SDL3 for it: see tools/windows/build.sh.
          windows =
            let
              mingw = pkgs.pkgsCross.mingw-msvcrt-x86_64;
            in
            windowsShell mingw "x86_64-pc-windows-gnu" mingw.windows.pthreads;
          windows-arm =
            let
              mingw = pkgs.pkgsCross.mingw-ucrt-aarch64;
              # Without the DLL form of the library, the linker puts it in the program.
              staticUnwind = pkgs.runCommand "static-libunwind" { } ''
                mkdir -p $out/lib
                ln -s ${mingw.llvmPackages.libunwind}/lib/libunwind.a $out/lib/
              '';
            in
            windowsShell mingw "aarch64-pc-windows-gnullvm" staticUnwind;
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
