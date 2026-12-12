# Assets

Maps need materials, textures, models and sounds. gitvmf finds them, tells which ones come with the game and which ones are your own, and records your own in `gitvmf.lock`.

## Where custom assets live

The project folder is laid out like a game folder: custom assets go in `materials/`, `models/`, `sound/` and `particles/` at the project root, with the same paths the game uses (`materials/cave/rock.vmt`, `models/cave/crate.mdl`). Point the game at the project folder (for example as a `custom/` folder or a search path) to play the map with them.

## What is found

References come from every `.vmf` file of the project (instances included):

- the material of every brush side, the sky (`skyname`, all six faces) and the detail sprites,
- overlay and decal materials (`material` and `texture` keyvalues) and sprites,
- models (`.mdl` values, such as `model` on props),
- sound files (values ending in `.wav`, `.mp3` or `.ogg`; soundscript names are not files and are left out).

Custom assets are followed further:

- a material (`.vmt`) leads to its textures (`$basetexture`, `$bumpmap`, `$envmapmask`, `$detail`, `$basetexture2` and the other texture parameters; `$envmap` unless it is `env_cubemap`), to materials it names (`$bottommaterial`, `$underwateroverlay`) and to the material a patch material includes;
- a model (`.mdl`) leads to `.vvd` and `.dx90.vtx` (always needed), to `.dx80.vtx`, `.sw.vtx`, `.vtx`, `.phy` and `.ani` when present, and to the materials named in the model, in each material folder the model lists.

## Custom, stock or missing

Each asset gets a status:

| Status    | Meaning |
| --------- | ------- |
| `custom`  | The file is in the project folder. Its size and SHA-256 are recorded. |
| `stock`   | The game ships it: it is in one of the search paths of the game's `gameinfo.txt`, as a loose file or inside a VPK archive. |
| `missing` | It is nowhere: the map will show errors or missing textures in game. |
| `unknown` | It is not in the project and the game was not found on this computer, so gitvmf cannot tell stock from missing. |

## `gitvmf.lock`

`gitvmf assets scan` writes `gitvmf.lock` at the project root, a TOML file listing custom and missing assets (and stock ones when `ignore_stock = false`), sorted by path:

```toml
version = 1

[[asset]]
path = "materials/cave/rock.vmt"
kind = "material"
status = "custom"
size = 214
sha256 = "9f2c..."
```

`kind` is `material`, `texture`, `model`, `modeldata` or `sound`. The lock is saved with the project, so every mapper sees what the maps need even when the assets themselves are not saved. `gitvmf assets check` compares it with the files on disk.

## Storage modes

`assets.mode` in `gitvmf.toml` decides whether custom assets are saved:

- `local` (default): assets stay on each computer. The asset folders are in the managed block of `.gitignore`; only `gitvmf.lock` is saved, so others can see what they need and check it.
- `lfs`: binary assets (`.vtf`, `.mdl`, `.vvd`, `.vtx`, `.phy`, `.ani`, `.wav`, `.mp3`, `.ogg`, `.pcf`) are saved with [Git LFS](https://git-lfs.com), which must be installed; material text files are saved normally. gitvmf enables Git LFS for the project and, when `assets.lfs_url` is set, writes `.lfsconfig` so the large files go to that server while the rest goes to the main one.
- `store`: an external content store, not available yet.

Changing the mode updates the managed blocks of `.gitignore` and `.gitattributes` the next time a gitvmf command runs.
