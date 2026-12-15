// Loads the WebAssembly of the game. `da-web` (flake.nix) makes two builds: pkg/simd/ with
// WebAssembly SIMD and pkg/base/ without it. The page loads the SIMD build when the
// browser has WebAssembly SIMD, else the base build. The query flag `?nosimd` (for
// example http://localhost:8000/?nosimd) loads the base build in all browsers, for tests.

// The smallest module with a SIMD instruction, encoded as in the binary format of the
// WebAssembly specification (https://webassembly.github.io/spec/core/binary/). It has one
// function of type [] -> [v128] with the body `i32.const 0; i8x16.splat`. A browser
// without SIMD does not know the type v128 (0x7B) or the prefix 0xFD, so it does not
// validate the module.
const SIMD_TEST_MODULE = new Uint8Array([
  0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // "\0asm", version 1
  0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7b, // type section: 1 type, func [] -> [v128]
  0x03, 0x02, 0x01, 0x00, // function section: 1 function, of type 0
  0x0a, 0x08, 0x01, 0x06, 0x00, // code section: 1 body of 6 bytes, no locals
  0x41, 0x00, // i32.const 0
  0xfd, 0x0f, // i8x16.splat (prefix 0xFD, opcode 15)
  0x0b, // end
]);

export const simd =
  !new URLSearchParams(location.search).has("nosimd") && WebAssembly.validate(SIMD_TEST_MODULE);

const glue = await import(simd ? "../pkg/simd/da_web.js" : "../pkg/base/da_web.js");
const exports = await glue.default();

export const { WebGame } = glue;

/** The size of the WebAssembly memory in bytes (it grows and never gets smaller). */
export const wasmMemoryBytes = () => exports.memory?.buffer.byteLength ?? 0;
