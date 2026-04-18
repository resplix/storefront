extern crate cbindgen;

use std::env;
use std::path::PathBuf;

fn main() {
    let crate_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let package_name = env::var("CARGO_PKG_NAME").unwrap();
    let output_file = PathBuf::from(&crate_dir).join("storefront.h");

    // Re-run the build script if any source file or common files change
    println!("cargo:rerun-if-changed=src/lib.rs");
    println!("cargo:rerun-if-changed=cbindgen.toml");

    let config = cbindgen::Config::from_file("cbindgen.toml")
        .expect("Unable to find cbindgen.toml");

    cbindgen::generate_with_config(&crate_dir, config)
        .unwrap_or_else(|err| {
            panic!("Unable to generate bindings for {}: {}", package_name, err);
        })
        .write_to_file(output_file);
}
