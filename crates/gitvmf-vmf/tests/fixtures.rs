//! Round-trip tests on the handcrafted fixtures in `tests/fixtures/vmf`.

use std::fs;
use std::path::{Path, PathBuf};

use gitvmf_vmf::{Document, Encoding, Newline};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/vmf")
}

fn fixture(name: &str) -> Vec<u8> {
    let path = fixtures_dir().join(name);
    fs::read(&path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn all_fixtures() -> Vec<(String, Vec<u8>)> {
    let mut fixtures: Vec<_> = fs::read_dir(fixtures_dir())
        .expect("fixtures directory")
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "vmf"))
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let bytes = fs::read(&path).unwrap();
            (name, bytes)
        })
        .collect();
    fixtures.sort();
    assert!(fixtures.len() >= 8, "fixtures are missing");
    fixtures
}

#[test]
fn every_fixture_round_trips_byte_for_byte() {
    for (name, bytes) in all_fixtures() {
        let document = Document::parse(&bytes).unwrap_or_else(|error| panic!("{name}: {error}"));
        let written = document.to_bytes().unwrap();
        assert!(written == bytes, "{name} did not round-trip");
    }
}

#[test]
fn hammer_style_fixtures_need_no_stored_formatting() {
    // Rewriting with all formatting dropped gives the same bytes only if
    // the parser recognized every node as Hammer style.
    for (name, bytes) in all_fixtures() {
        if name == "formatting.vmf" {
            continue;
        }
        let mut document = Document::parse(&bytes).unwrap();
        assert_eq!(document.newline(), Newline::CrLf, "{name}");
        document.reset_format();
        assert!(
            document.to_bytes().unwrap() == bytes,
            "{name} has formatting the writer would not generate"
        );
    }
}

#[test]
fn unusual_formatting_is_parsed_correctly() {
    let document = Document::parse(&fixture("formatting.vmf")).unwrap();
    assert_eq!(document.newline(), Newline::Lf);
    assert_eq!(document.encoding(), Encoding::Utf8);
    let version = document.block("versioninfo").unwrap();
    assert_eq!(version.get("editorversion"), Some("400"));
    assert_eq!(version.get("editorbuild"), Some("9540"));
    assert_eq!(version.get("mapversion"), Some("1"));
    let world = document.block("world").unwrap();
    assert_eq!(
        world.get("message"),
        Some("a value with {braces} and // slashes")
    );
    assert_eq!(world.get("empty"), Some(""));
    assert_eq!(world.get("multiline"), Some("first line\nsecond line"));
    assert_eq!(world.get_all("dup").collect::<Vec<_>>(), ["1", "2"]);
    assert_eq!(world.get("unicode"), Some("caf\u{e9} \u{2713}"));
    assert_eq!(world.block("solid").unwrap().get("id"), Some("2"));
    let unknown = document.block("unknown_tool_block").unwrap();
    assert_eq!(unknown.get("setting"), Some("value"));
}

#[test]
fn windows_1252_text_is_decoded() {
    let document = Document::parse(&fixture("windows1252.vmf")).unwrap();
    assert_eq!(document.encoding(), Encoding::Windows1252);
    let world = document.block("world").unwrap();
    assert_eq!(
        world.get("comment"),
        Some("Se\u{f1}al de prueba, precio 5 \u{20ac}")
    );
    let entity = document.block("entity").unwrap();
    assert_eq!(
        entity.get("message"),
        Some("Bienvenido a la caba\u{f1}a \u{201c}gitvmf\u{201d}")
    );
}

#[test]
fn escape_separated_connections_are_kept() {
    let document = Document::parse(&fixture("entities.vmf")).unwrap();
    let relay = document
        .blocks_named("entity")
        .find(|entity| entity.get("classname") == Some("logic_relay"))
        .unwrap();
    let connections = relay.block("connections").unwrap();
    assert_eq!(
        connections.get_all("OnTrigger").collect::<Vec<_>>(),
        [
            "alarm_sound\u{1b}PlaySound\u{1b}\u{1b}0\u{1b}-1",
            "alarm_sound\u{1b}StopSound\u{1b}\u{1b}10\u{1b}-1"
        ]
    );
}

#[test]
fn edits_only_change_the_edited_lines() {
    let bytes = fixture("brushes.vmf");
    let mut document = Document::parse(&bytes).unwrap();
    let world = document.block_mut("world").unwrap();
    world.set("skyname", "sky_gitvmf_night");
    let written = String::from_utf8(document.to_bytes().unwrap()).unwrap();
    let original = String::from_utf8(bytes).unwrap();
    let changed: Vec<_> = original
        .lines()
        .zip(written.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(
        changed,
        [(
            "\t\"skyname\" \"sky_gitvmf_test\"",
            "\t\"skyname\" \"sky_gitvmf_night\""
        )]
    );
    assert_eq!(original.lines().count(), written.lines().count());
}
