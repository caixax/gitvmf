//! Helpers shared by the integration tests.

use std::fs;
use std::path::{Path, PathBuf};

use gitvmf_vmf::Document;

/// The directory with the handcrafted VMF fixtures.
pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/vmf")
}

/// Raw bytes of a fixture.
pub fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = fixtures_dir().join(name);
    fs::read(&path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// A parsed fixture.
pub fn fixture(name: &str) -> Document {
    Document::parse(&fixture_bytes(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}
