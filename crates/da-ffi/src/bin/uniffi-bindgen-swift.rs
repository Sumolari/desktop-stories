//! Writes the Swift bindings of the library: `cargo run -p da-ffi --features bindgen --bin
//! uniffi-bindgen-swift -- LIBRARY OUT_DIR --swift-sources --headers --modulemap`.

fn main() {
    uniffi::uniffi_bindgen_swift();
}
