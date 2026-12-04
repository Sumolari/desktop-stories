//! Makes the Rust types and their JSON code from the schema. `protox` compiles the
//! schema, so the build does not need `protoc`.

use std::error::Error;

use prost::Message as _;

const SCHEMAS: [&str; 2] = [
    "proto/da/stream/v1/stream.proto",
    "proto/da/control/v1/control.proto",
];

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=proto");
    let descriptors = protox::compile(SCHEMAS, ["proto"])?;
    let encoded = descriptors.encode_to_vec();
    prost_build::Config::new().compile_fds(descriptors)?;
    pbjson_build::Builder::new()
        .register_descriptors(&encoded)?
        .build(&[".da"])?;
    Ok(())
}
