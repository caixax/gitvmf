//! Pictures of materials and textures, as Hammer shows them in its texture
//! browser: the material's `%tooltexture` or `$basetexture`, read from the
//! project folder or from the game.

use std::path::{Path, PathBuf};

use gitvmf_vmf::{Block, Document};

use super::game::{GameFiles, asset_path};
use super::vtf::{self, Image};

/// How many `include` steps of patch materials are followed.
const INCLUDE_DEPTH: usize = 4;

/// Finds and reads the textures of materials for previews. Files in the
/// project folder come first, as the game would load them from a custom
/// folder, then the game's own files.
#[derive(Debug, Clone)]
pub struct TextureFinder {
    root: PathBuf,
    game: Option<GameFiles>,
}

impl TextureFinder {
    /// A finder for a project folder and its game's files, if found.
    pub fn new(root: &Path, game: Option<GameFiles>) -> TextureFinder {
        TextureFinder {
            root: root.to_path_buf(),
            game,
        }
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let path = asset_path(path);
        std::fs::read(self.root.join(&path))
            .ok()
            .or_else(|| self.game.as_ref()?.read(&path))
    }

    /// A picture of a material at most `max_size` pixels wide and high.
    /// `material` is a material name as maps use it (`brick/wall01`), or a
    /// path to a `.vmt` or `.vtf` file under `materials/`. `None` when the
    /// material or its texture is not found or cannot be read.
    pub fn material(&self, material: &str, max_size: u32) -> Option<Image> {
        let path = asset_path(material);
        let name = path.strip_prefix("materials/").unwrap_or(&path);
        if let Some(texture) = name.strip_suffix(".vtf") {
            return self.texture(texture, max_size);
        }
        let name = name.strip_suffix(".vmt").unwrap_or(name);
        match self.base_texture(&format!("materials/{name}.vmt"), INCLUDE_DEPTH) {
            Some(texture) => self.texture(&texture, max_size),
            None => self.texture(name, max_size),
        }
    }

    fn texture(&self, name: &str, max_size: u32) -> Option<Image> {
        let name = asset_path(name);
        let name = name.strip_prefix("materials/").unwrap_or(&name);
        let name = name.strip_suffix(".vtf").unwrap_or(name);
        let bytes = self.read(&format!("materials/{name}.vtf"))?;
        vtf::decode(&bytes, max_size).ok()
    }

    /// The texture a material shows in Hammer.
    fn base_texture(&self, vmt: &str, depth: usize) -> Option<String> {
        let bytes = self.read(vmt)?;
        let document = Document::parse(&bytes).ok()?;
        let shader = document.blocks().next()?;
        if let Some(texture) = texture_key(shader) {
            return Some(texture);
        }
        if shader.is_named("patch") {
            for section in ["replace", "insert"] {
                if let Some(texture) = shader.block(section).and_then(texture_key) {
                    return Some(texture);
                }
            }
            let include = shader.get("include")?;
            if depth > 0 {
                return self.base_texture(include, depth - 1);
            }
        }
        None
    }
}

fn texture_key(block: &Block) -> Option<String> {
    ["%tooltexture", "$basetexture"]
        .iter()
        .find_map(|key| block.get(key))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::vtf::tests::vtf;

    #[test]
    fn materials_lead_to_their_textures() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |path: &str, bytes: &[u8]| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        };
        let red = vtf(0, 1, 1, &[&[255, 0, 0, 255]]);
        let blue = vtf(0, 1, 1, &[&[0, 0, 255, 255]]);
        write("materials/test/red.vtf", &red);
        write("materials/test/blue.vtf", &blue);
        write(
            "materials/test/wall.vmt",
            b"LightmappedGeneric\n{\n\t$basetexture \"test/red\"\n}\n",
        );
        write(
            "materials/test/tool.vmt",
            b"\"UnlitGeneric\"\n{\n\t\"%tooltexture\" \"test/blue\"\n\t\"$basetexture\" \"test/red\"\n}\n",
        );
        write(
            "materials/test/patched.vmt",
            b"patch\n{\n\tinclude \"materials/test/wall.vmt\"\n\tinsert\n\t{\n\t\t$envmap env_cubemap\n\t}\n}\n",
        );
        let finder = TextureFinder::new(root, None);
        let pixel = |material: &str| finder.material(material, 64).map(|image| image.rgba);
        assert_eq!(pixel("TEST/WALL"), Some(vec![255, 0, 0, 255]));
        assert_eq!(pixel("test/tool"), Some(vec![0, 0, 255, 255]));
        assert_eq!(pixel("test/patched"), Some(vec![255, 0, 0, 255]));
        assert_eq!(pixel("materials/test/blue.vtf"), Some(vec![0, 0, 255, 255]));
        assert_eq!(pixel("materials/test/wall.vmt"), Some(vec![255, 0, 0, 255]));
        assert_eq!(pixel("test/missing"), None);
    }
}
