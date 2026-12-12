//! Dependencies of materials and models: the textures a material uses, the
//! files and materials a model needs.

use super::game::asset_path;
use super::refs::{AssetKind, material_path, texture_path};

/// Material parameters that name textures.
const TEXTURE_PARAMETERS: [&str; 22] = [
    "$basetexture",
    "$basetexture2",
    "$basetexture3",
    "$basetexture4",
    "$bumpmap",
    "$bumpmap2",
    "$normalmap",
    "$normalmap2",
    "$envmapmask",
    "$detail",
    "$detail2",
    "$blendmodulatetexture",
    "$selfillummask",
    "$selfillumtexture",
    "$phongexponenttexture",
    "$lightwarptexture",
    "$ambientoccltexture",
    "$tintmasktexture",
    "$texture2",
    "$iris",
    "$corneatexture",
    "$flowmap",
];

/// Material parameters that name other materials.
const MATERIAL_PARAMETERS: [&str; 3] = ["$bottommaterial", "$underwateroverlay", "$crackmaterial"];

/// The strings of KeyValues text, ignoring braces, comments and platform
/// conditions such as `[$X360]`, so material files that the strict map
/// parser would refuse can still be read.
fn tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let mut token = String::new();
                for c in chars.by_ref() {
                    if c == '"' {
                        break;
                    }
                    token.push(c);
                }
                tokens.push(token);
            }
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '[' => {
                for c in chars.by_ref() {
                    if c == ']' {
                        break;
                    }
                }
            }
            '{' | '}' => {}
            c if c.is_whitespace() => {}
            c => {
                let mut token = String::from(c);
                while let Some(&next) = chars.peek() {
                    if next.is_whitespace() || matches!(next, '"' | '{' | '}') {
                        break;
                    }
                    token.push(next);
                    chars.next();
                }
                tokens.push(token);
            }
        }
    }
    tokens
}

/// The textures and materials a material (`.vmt` text) uses.
pub fn material_dependencies(text: &str) -> Vec<(String, AssetKind)> {
    let tokens = tokens(text);
    let mut deps = Vec::new();
    for pair in tokens.windows(2) {
        let (key, value) = (pair[0].to_ascii_lowercase(), pair[1].trim());
        if value.is_empty() || value.starts_with('$') && !key.starts_with('$') {
            continue;
        }
        if TEXTURE_PARAMETERS.contains(&key.as_str())
            || key == "$envmap" && !value.eq_ignore_ascii_case("env_cubemap")
        {
            deps.push((texture_path(value), AssetKind::Texture));
        } else if MATERIAL_PARAMETERS.contains(&key.as_str()) {
            deps.push((material_path(value), AssetKind::Material));
        } else if key == "include" {
            deps.push((asset_path(value), AssetKind::Material));
        }
    }
    deps.sort();
    deps.dedup();
    deps
}

/// The files that come with a model: vertex data, meshes for each renderer,
/// physics and animations. Only `.vvd` and `.dx90.vtx` are always needed.
pub fn model_companions(model: &str) -> Vec<(String, bool)> {
    let stem = model.strip_suffix(".mdl").unwrap_or(model);
    vec![
        (format!("{stem}.vvd"), true),
        (format!("{stem}.dx90.vtx"), true),
        (format!("{stem}.dx80.vtx"), false),
        (format!("{stem}.sw.vtx"), false),
        (format!("{stem}.vtx"), false),
        (format!("{stem}.phy"), false),
        (format!("{stem}.ani"), false),
    ]
}

/// The materials a model (`.mdl` bytes) uses: for each texture name, one
/// candidate path per material folder of the model, in the order the game
/// tries them. Returns nothing for files that are not Source models.
pub fn model_materials(bytes: &[u8]) -> Vec<Vec<String>> {
    let read = |at: usize| -> Option<usize> {
        let b = bytes.get(at..at + 4)?;
        usize::try_from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok()
    };
    let string = |at: usize| -> Option<String> {
        let rest = bytes.get(at..)?;
        let end = rest.iter().position(|&b| b == 0)?;
        Some(String::from_utf8_lossy(&rest[..end]).into_owned())
    };
    if bytes.get(..4) != Some(b"IDST") {
        return Vec::new();
    }
    let (Some(texture_count), Some(texture_index), Some(folder_count), Some(folder_index)) =
        (read(204), read(208), read(212), read(216))
    else {
        return Vec::new();
    };
    let folders: Vec<String> = (0..folder_count.min(64))
        .filter_map(|i| string(read(folder_index + i * 4)?))
        .map(|folder| {
            let folder = asset_path(&folder);
            if folder.is_empty() || folder.ends_with('/') {
                folder
            } else {
                format!("{folder}/")
            }
        })
        .collect();
    (0..texture_count.min(1024))
        .filter_map(|i| {
            let entry = texture_index + i * 64;
            string(entry + read(entry)?)
        })
        .map(|name| {
            folders
                .iter()
                .map(|folder| material_path(&format!("{folder}{name}")))
                .collect()
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn material_textures_and_includes() {
        let vmt = r#"// a comment
"LightmappedGeneric"
{
	"$basetexture" "gitvmf_test/Rock"
	$bumpmap gitvmf_test\rock_normal
	"$envmap" "env_cubemap"
	"$envmapmask" "gitvmf_test/rock_mask" [!$X360]
	"$surfaceprop" "rock"
	"$bottommaterial" "gitvmf_test/water_below"
	"Proxies" { "AnimatedTexture" { "animatedtexturevar" "$basetexture" } }
}
"#;
        assert_eq!(
            material_dependencies(vmt),
            [
                (
                    "materials/gitvmf_test/rock.vtf".to_owned(),
                    AssetKind::Texture
                ),
                (
                    "materials/gitvmf_test/rock_mask.vtf".to_owned(),
                    AssetKind::Texture
                ),
                (
                    "materials/gitvmf_test/rock_normal.vtf".to_owned(),
                    AssetKind::Texture
                ),
                (
                    "materials/gitvmf_test/water_below.vmt".to_owned(),
                    AssetKind::Material
                ),
            ]
        );
        let patch =
            "patch { include \"materials/gitvmf_test/base.vmt\" replace { $basetexture x } }";
        assert!(material_dependencies(patch).contains(&(
            "materials/gitvmf_test/base.vmt".to_owned(),
            AssetKind::Material
        )));
    }

    /// A minimal Source model header with the given material folders and
    /// texture names, built by hand.
    pub(crate) fn model(folders: &[&str], textures: &[&str]) -> Vec<u8> {
        let mut bytes = vec![0u8; 220];
        bytes[..4].copy_from_slice(b"IDST");
        bytes[4..8].copy_from_slice(&48i32.to_le_bytes());
        let put = |bytes: &mut Vec<u8>, at: usize, value: usize| {
            bytes[at..at + 4].copy_from_slice(&i32::try_from(value).unwrap().to_le_bytes());
        };
        let texture_index = bytes.len();
        bytes.resize(texture_index + textures.len() * 64, 0);
        let folder_index = bytes.len();
        bytes.resize(folder_index + folders.len() * 4, 0);
        for (i, name) in textures.iter().enumerate() {
            let entry = texture_index + i * 64;
            let offset = bytes.len() - entry;
            put(&mut bytes, entry, offset);
            bytes.extend(name.as_bytes());
            bytes.push(0);
        }
        for (i, folder) in folders.iter().enumerate() {
            let at = bytes.len();
            put(&mut bytes, folder_index + i * 4, at);
            bytes.extend(folder.as_bytes());
            bytes.push(0);
        }
        put(&mut bytes, 204, textures.len());
        put(&mut bytes, 208, texture_index);
        put(&mut bytes, 212, folders.len());
        put(&mut bytes, 216, folder_index);
        bytes
    }

    #[test]
    fn model_materials_from_the_header() {
        let bytes = model(
            &["models\\gitvmf_test\\", "models/shared"],
            &["Crate01", "crate01_lid"],
        );
        assert_eq!(
            model_materials(&bytes),
            [
                vec![
                    "materials/models/gitvmf_test/crate01.vmt".to_owned(),
                    "materials/models/shared/crate01.vmt".to_owned()
                ],
                vec![
                    "materials/models/gitvmf_test/crate01_lid.vmt".to_owned(),
                    "materials/models/shared/crate01_lid.vmt".to_owned()
                ],
            ]
        );
        assert!(model_materials(b"not a model").is_empty());
        let companions = model_companions("models/a/crate.mdl");
        assert_eq!(companions[0], ("models/a/crate.vvd".to_owned(), true));
        assert_eq!(companions[1], ("models/a/crate.dx90.vtx".to_owned(), true));
    }
}
