//! Opt-in checks on real maps kept outside the repository.
//!
//! Real maps cannot be committed, so point `GITVMF_REAL_MAPS` at a folder of
//! `.vmf` files (searched recursively) and run:
//!
//! ```text
//! cargo test --release -p gitvmf-vmf --test real_maps -- --ignored --nocapture
//! ```
//!
//! The test fails if any map does not round-trip byte for byte. It also
//! prints, per map, whether the layout is exactly Hammer style, id problems
//! and brushes whose geometry cannot be computed.

use std::path::{Path, PathBuf};
use std::time::Instant;
use std::{env, fs};

use gitvmf_vmf::Document;

fn find_maps(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            find_maps(&path, out);
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("vmf"))
        {
            out.push(path);
        }
    }
}

#[test]
#[ignore = "needs GITVMF_REAL_MAPS pointing to a folder of real maps"]
fn real_maps_round_trip() {
    let dir = env::var_os("GITVMF_REAL_MAPS")
        .map(PathBuf::from)
        .expect("set GITVMF_REAL_MAPS to a folder with .vmf files");
    let mut maps = Vec::new();
    find_maps(&dir, &mut maps);
    maps.sort();
    assert!(!maps.is_empty(), "no .vmf files under {}", dir.display());

    let mut failures = Vec::new();
    for path in &maps {
        let name = path.strip_prefix(&dir).unwrap_or(path).display();
        let bytes = fs::read(path).expect("readable map");
        let started = Instant::now();
        let document = match Document::parse(&bytes) {
            Ok(document) => document,
            Err(error) => {
                println!("{name}: PARSE ERROR {error}");
                failures.push(path.clone());
                continue;
            }
        };
        let parse_time = started.elapsed();
        if document.to_bytes().ok().as_deref() != Some(bytes.as_slice()) {
            println!("{name}: ROUND-TRIP FAILED");
            failures.push(path.clone());
            continue;
        }

        let mut reformatted = document.clone();
        reformatted.reset_format();
        let hammer_style = reformatted.to_bytes().ok().as_deref() == Some(bytes.as_slice());
        let id_problems = document.id_problems();
        let solids = document.solids().count();
        let bad_geometry: Vec<_> = document
            .solids()
            .filter_map(|solid| solid.geometry().err().map(|error| (solid.id(), error)))
            .collect();

        println!(
            "{name}: ok, {:.1} MB, parsed in {parse_time:.0?}, {:?}, {:?}, hammer style: {hammer_style}, \
             {solids} brushes, {} id problems, {} brushes without geometry",
            bytes.len() as f64 / 1_048_576.0,
            document.newline(),
            document.encoding(),
            id_problems.len(),
            bad_geometry.len(),
        );
        for problem in id_problems.iter().take(10) {
            println!("    id problem: {problem}");
        }
        for (id, error) in bad_geometry.iter().take(10) {
            println!("    brush {id:?}: {error}");
        }
    }
    assert!(failures.is_empty(), "maps that failed: {failures:?}");
}
