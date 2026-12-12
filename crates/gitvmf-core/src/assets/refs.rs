//! Asset references: what maps, materials and models need.

use gitvmf_vmf::Document;
use serde::{Deserialize, Serialize};

use super::game::asset_path;

/// What kind of file an asset is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssetKind {
    /// A material (`.vmt`).
    Material,
    /// A texture (`.vtf`).
    Texture,
    /// A model (`.mdl`).
    Model,
    /// A file that belongs to a model (`.vvd`, `.vtx`, `.phy`, `.ani`).
    ModelData,
    /// A sound (`.wav`, `.mp3`, `.ogg`).
    Sound,
}

/// One asset something needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRef {
    /// Path inside the game, such as `materials/brick/wall.vmt`.
    pub path: String,
    /// What kind of file it is.
    pub kind: AssetKind,
    /// What needs it, such as `mapsrc/cave.vmf: solid 12`.
    pub used_by: String,
}

const SOUND_EXTENSIONS: [&str; 3] = [".wav", ".mp3", ".ogg"];
const SKY_FACES: [&str; 6] = ["rt", "bk", "lf", "ft", "up", "dn"];

/// The kind of a file by its extension, if it is an asset.
pub fn kind_of(path: &str) -> Option<AssetKind> {
    let path = path.to_ascii_lowercase();
    let extension = path.rsplit_once('.').map(|(_, ext)| ext)?;
    Some(match extension {
        "vmt" => AssetKind::Material,
        "vtf" => AssetKind::Texture,
        "mdl" => AssetKind::Model,
        "vvd" | "vtx" | "phy" | "ani" => AssetKind::ModelData,
        "wav" | "mp3" | "ogg" => AssetKind::Sound,
        _ => return None,
    })
}

/// `materials/<name>.vmt` for a material name as written in maps.
pub fn material_path(name: &str) -> String {
    let name = asset_path(name);
    let name = name.strip_prefix("materials/").unwrap_or(&name);
    let name = name.strip_suffix(".vmt").unwrap_or(name);
    format!("materials/{name}.vmt")
}

/// `materials/<name>.vtf` for a texture name as written in materials.
pub fn texture_path(name: &str) -> String {
    let name = asset_path(name);
    let name = name.strip_prefix("materials/").unwrap_or(&name);
    let name = name.strip_suffix(".vtf").unwrap_or(name);
    format!("materials/{name}.vtf")
}

/// `sound/<name>` for a sound file name, without the special characters
/// that mark how a sound plays.
fn sound_path(name: &str) -> String {
    let name = asset_path(name.trim_start_matches([
        '*', '#', '@', ')', '(', '^', '<', '>', '}', '$', '!', '?', '&', '~', '`', '+', '%',
    ]));
    let name = name.strip_prefix("sound/").unwrap_or(&name);
    format!("sound/{name}")
}

/// Every asset a map refers to directly.
pub fn map_references(document: &Document, map: &str) -> Vec<AssetRef> {
    let mut refs = Vec::new();
    let mut add = |path: String, kind, used_by: String| {
        refs.push(AssetRef {
            path,
            kind,
            used_by: format!("{map}: {used_by}"),
        });
    };
    for solid in document.solids() {
        let id = solid.id().map(|id| id.to_string()).unwrap_or_default();
        for side in solid.sides() {
            if let Ok(material) = side.material()
                && !material.trim().is_empty()
            {
                add(
                    material_path(material),
                    AssetKind::Material,
                    format!("solid {id}"),
                );
            }
        }
    }
    if let Some(world) = document.world() {
        if let Some(sky) = world.skyname().filter(|sky| !sky.trim().is_empty()) {
            for face in SKY_FACES {
                add(
                    material_path(&format!("skybox/{sky}{face}")),
                    AssetKind::Material,
                    "sky".to_owned(),
                );
            }
        }
        if let Some(detail) = world
            .get("detailmaterial")
            .filter(|value| !value.is_empty())
        {
            add(
                material_path(detail),
                AssetKind::Material,
                "detail sprites".to_owned(),
            );
        }
    }
    for entity in document.entities() {
        let id = entity.id().map(|id| id.to_string()).unwrap_or_default();
        let who = format!("entity {id} {}", entity.classname().unwrap_or_default());
        for pair in entity.key_values() {
            let value = pair.value.trim();
            let lower = value.to_ascii_lowercase();
            if value.is_empty() || value.starts_with('*') && pair.is_key("model") {
                continue;
            }
            if lower.ends_with(".mdl") {
                add(asset_path(value), AssetKind::Model, who.clone());
            } else if lower.ends_with(".vmt") || lower.ends_with(".spr") {
                let name = &value[..value.len() - 4];
                add(material_path(name), AssetKind::Material, who.clone());
            } else if pair.is_key("material") || pair.is_key("texture") {
                add(material_path(value), AssetKind::Material, who.clone());
            } else if SOUND_EXTENSIONS.iter().any(|ext| lower.ends_with(ext)) {
                add(sound_path(value), AssetKind::Sound, who.clone());
            }
        }
    }
    refs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_materials_models_sounds_and_sky() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/vmf/entities.vmf");
        let document = Document::parse(&std::fs::read(path).unwrap()).unwrap();
        let refs = map_references(&document, "cave.vmf");
        let has = |path: &str, kind| refs.iter().any(|r| r.path == path && r.kind == kind);
        assert!(has(
            "materials/gitvmf_test/metal_door.vmt",
            AssetKind::Material
        ));
        assert!(has(
            "materials/gitvmf_test/decal_arrow.vmt",
            AssetKind::Material
        ));
        assert!(has("models/gitvmf_test/crate01.mdl", AssetKind::Model));
        assert!(has("sound/gitvmf_test/alarm_loop.wav", AssetKind::Sound));
        assert!(has(
            "materials/skybox/sky_gitvmf_testup.vmt",
            AssetKind::Material
        ));
        assert!(has(
            "materials/detail/detailsprites.vmt",
            AssetKind::Material
        ));
        let door = refs
            .iter()
            .find(|r| r.path.ends_with("metal_door.vmt"))
            .unwrap();
        assert_eq!(door.used_by, "cave.vmf: solid 7");
    }

    #[test]
    fn names_become_paths() {
        assert_eq!(
            material_path("TOOLS/TOOLSNODRAW"),
            "materials/tools/toolsnodraw.vmt"
        );
        assert_eq!(texture_path("brick\\wall.vtf"), "materials/brick/wall.vtf");
        assert_eq!(sound_path("#)ambient/alarm.wav"), "sound/ambient/alarm.wav");
        assert_eq!(kind_of("models/a.dx90.vtx"), Some(AssetKind::ModelData));
        assert_eq!(kind_of("readme.txt"), None);
    }
}
