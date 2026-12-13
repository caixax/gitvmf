# Command line

```
gitvmf [-C <folder>] [-v] <command> [options]
```

| Option          | Meaning |
| --------------- | ------- |
| `-C <folder>`   | Run as if gitvmf was started in that folder. |
| `-v, --verbose` | Print diagnostic output on stderr. |
| `-h, --help`    | Show help, also per command (`gitvmf init --help`). |
| `-V, --version` | Show the version. |

The `GITVMF_LOG` environment variable sets the diagnostic filter using [`tracing` filter syntax](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html), for example `GITVMF_LOG=debug`.

**Exit codes**: `0` success, `1` the command failed (the reason is printed as `error: ...` on stderr), `2` the command line is wrong.

Commands that find their project look for `gitvmf.toml` in the current folder and the folders above it, so they work from any subfolder.

## `gitvmf init`

```
gitvmf init [<folder>] [--title <title>] [--game <id>] [--map <path>]... [--json]
```

Creates a project in `<folder>` (default: the current folder, created if needed):

1. writes `gitvmf.toml` with comments (see [config.md](config.md)),
2. adds gitvmf's managed blocks to `.gitignore` (compiled maps, compiler output, autosaves, releases and exports) and `.gitattributes` (map sources stored byte for byte); lines outside the blocks are kept,
3. starts the history, or reuses the one already in the folder,
4. saves the first version with those files and every `.vmf` file found (hidden and `autosave` folders are skipped).

Other files, such as materials, are not saved by `init`; they appear in `gitvmf status`.

| Option          | Default |
| --------------- | ------- |
| `--title`       | The folder name. |
| `--game`        | The only game installed on this computer; required when there are none or several. |
| `--map`         | Every `.vmf` file in the folder. Repeat the option for several maps. |
| `--json`        | Print the result as JSON instead of text. |

`init` refuses to run when the folder already is a project, when it is inside another project's history, when the title is not usable as a file name, or when your name and email are not known (set them with `gitvmf config user set name ...` and `... email ...`, or in git). In all these cases nothing is written.

## `gitvmf status`

```
gitvmf status [--json]
```

Shows the project, its branch and last saved version, then every file that differs from the last saved version, grouped as maps, assets, project files and other files:

```
Project "kz_cave" for hl2mp, branch main, last saved version d49612a

Not saved yet:
  Maps:
    modified  mapsrc/kz_cave.vmf
  Assets:
    new       materials/kz/rock.vtf

warning: mapsrc/arena.vmf is listed in gitvmf.toml but does not exist
```

Files ignored by the project (compiled maps, logs) are not listed. After the changes, setup problems are printed: configuration errors and warnings, listed maps that do not exist, and a game that is not installed.

With `--json`:

```json
{
  "root": "C:\\maps\\kz_cave",
  "title": "kz_cave",
  "game": "hl2mp",
  "branch": "main",
  "saved_version": "d49612a",
  "changes": [
    { "path": "mapsrc/kz_cave.vmf", "kind": "modified", "category": "map" },
    { "path": "mapsrc/b.vmf", "kind": "renamed", "category": "map", "from": "mapsrc/a.vmf" }
  ],
  "issues": [
    { "severity": "warning", "message": "..." }
  ]
}
```

| Field           | Values |
| --------------- | ------ |
| `branch`        | Branch name, or `null` when none is checked out. |
| `saved_version` | Short id of the last saved version, or `null` before the first save. |
| `kind`          | `added`, `modified`, `deleted`, `renamed`, `conflicted` |
| `category`      | `map`, `asset`, `project`, `other` |
| `from`          | Only for `renamed`: the previous path. |
| `severity`      | `warning` or `error` |

Paths are relative to the project folder and use `/`.

A map that was only opened and saved again in Hammer is not listed: gitvmf ignores editor state such as cameras and grid settings (see [storage.md](storage.md)).

## `gitvmf save`

```
gitvmf save [-m <message>] [--json]
```

Saves every changed file as a new version (`gitvmf commit` does the same). Assets are left out while `assets.mode` is `local`: they stay on this computer and the command says how many were left out. Without `-m`, the message is written from the changes, for example `cave.vmf: 2 entities changed`, or `Update 3 maps` followed by one line per map. When nothing changed (including maps that were only saved again), the command fails with "there are no changes to save".

## `gitvmf log`

```
gitvmf log [<file>] [-n <count>] [--changes] [--json]
```

Lists the saved versions, newest first: short id, when it was saved, author, the branches and tags pointing at it, and the message. When is said the way people say it (`just now`, `3 hours ago`, `yesterday`, `4 days ago`) and becomes the date after a week. With a file, only the versions that changed it. With `--changes`, each version is followed by one line per changed file, such as `mapsrc/cave.vmf: 2 solids changed` or `mapsrc/arena.vmf: new map`.

```
e616b9f  2 hours ago  Ana Mapper  [lights] cave.vmf: 1 entity changed
46a9acc  yesterday    Ana Mapper  [main, v0.1] Faster door
c1d3bdc  2026-11-30   Bo Mapper   Start project cave
```

With `--json`, each version has `id`, `short`, `parents`, `author`, `email`, `date` (`YYYY-MM-DD HH:MM` in the author's time zone), `timestamp` (seconds since 1970), `summary`, `body` (when there is one), `labels` (branches and tags, when there are some) and, with `--changes`, `changes`: a list of `{ "path", "kind", "category", "description" }`.

## `gitvmf show`

```
gitvmf show [<version>] [--json]
```

Shows a version (default: the last one) with its author, date and message, followed by what it changed compared with the version before it, map objects included. A version is an id from `gitvmf log` (the first characters are enough), a branch or tag name, or a relative name such as `HEAD~1` (the version before the last one). With `--json`, prints `{ "version": ..., "changes": ... }`, where `version` is as in `gitvmf log --json` and `changes` is in the [diff JSON format](diff-json.md).

## `gitvmf diff`

```
gitvmf diff [<from> [<to>]] [--json] [--vmf <file> [--map <path>]]
```

Shows what changed between two versions, object by object for maps:

| Command                    | Compares |
| -------------------------- | -------- |
| `gitvmf diff`              | the last saved version with the files on disk |
| `gitvmf diff <from>`       | a version with the files on disk |
| `gitvmf diff <from> <to>`  | two versions |

```
mapsrc/cave.vmf (changed)
  ~ map settings: skyname sky_day01_01 -> sky_night
  ~ solid 23: moved +64 X from (0 0 32) to (64 0 32)
  ~ solid 24 at (128 0 32): material TOOLS/TOOLSNODRAW -> DEV/DEV_MEASUREGENERIC01B on 2 sides
  ~ solid 25 at (-96 160 48): resized from 64 x 64 x 64 to 64 x 64 x 96
  + solid 45 at (64 32 16), size 128 x 64 x 32
  - solid 12 at (288 32 32), size 64 x 64 x 64
  ~ entity 7 func_door 'door_spawn' at (0 256 64): speed 100 -> 150; new output OnFullyOpen > relay.Trigger
      ~ solid 8: moved +16 Z from (0 256 48) to (0 256 64)
  - entity 9 ambient_generic 'alarm' at (64 -64 32)
materials/cave/rock.vtf (new, asset)
```

`+` is added (green in a terminal), `-` removed (red), `~` changed (yellow). Solids of a brush entity are listed under it. Coordinates are Hammer world units: the origin of a point entity, else the middle of the brush or brush entity (for a removed object, where it was). A moved object shows where it was and where it is now. With `--json` the result is printed in the [diff JSON format](diff-json.md).

With `--vmf <file>`, gitvmf writes a map that opens in Hammer instead: the newer version with the changed objects in the visgroups `gitvmf_added`, `gitvmf_modified` and `gitvmf_removed`, colored green, yellow and red, and the removed objects copied back so they can be seen. When several maps changed, choose one with `--map <path>`.

Plain `git diff` in a project uses the same object by object description.

## `gitvmf blame`

```
gitvmf blame <name-or-id> [--map <path>] [--json]
```

Shows the history of one solid or entity: which saved versions created, changed or removed it, who saved them and when, and what changed. The object is looked up in the last saved version, by entity name (`targetname`, ignoring case) or by solid or entity id, in every map or only in `--map`. A name used by several entities is refused with the list of matches.

For entities, a second part lists each current keyvalue with the version, date and author that gave it its value:

```
entity 6 func_door 'door_main' in mapsrc/cave.vmf

History
  + c1d3bdc  2026-12-12 21:03  Ana Mapper  Start project cave
  ~ 46a9acc  2026-12-12 21:05  Bo Mapper   Faster door
      ~ entity 6 func_door 'door_main' at (0 256 64): speed 100 -> 150

Keyvalues
  classname   func_door  c1d3bdc  2026-12-12 21:03  Ana Mapper
  speed       150        46a9acc  2026-12-12 21:05  Bo Mapper
```

Blame reads every saved version of the map, so on long histories of large maps it takes a moment. With `--json`, prints `{ "target", "events", "key_values" }`; events use the object format of [diff-json.md](diff-json.md) for their `changes`.

## `gitvmf branch`

```
gitvmf branch [list] [--json]
gitvmf branch new <name> [--from <version>] [--switch]
gitvmf branch switch <name>
gitvmf branch delete <name> [--force]
```

A branch is a separate line of versions, for example to try a new layout without touching the main one. `gitvmf branch` lists the branches with their last version, marking the current one with `*`. `new` starts a branch at the last saved version (or `--from` another one) and `--switch` moves to it right away. Branch names use letters, digits, `-`, `_` and `/`, without spaces.

`switch` writes the files of the other branch to disk, with each map getting back the cameras and grid settings remembered for it. It is refused while files have unsaved changes, so work is never carried to the wrong branch: save first. New files that were never saved are left where they are, unless the other branch has a file with the same name.

`delete` removes a branch other than the current one. When some of its versions are on no other branch, deleting would lose them, so it is refused unless `--force` is given.

## `gitvmf merge`

```
gitvmf merge <branch> [--json]
gitvmf merge --abort
```

Merges another branch into the current one, maps object by object (see [merge.md](merge.md)). It is refused while files have unsaved changes. For each map it prints the changes taken from the other branch, the objects that got new ids and the conflicts. Without conflicts the merge is saved right away as a new version. With conflicts (exit code 1) the merge stays open: resolve them in Hammer using the visgroups `gitvmf_conflict_ours` and `gitvmf_conflict_theirs`, then `gitvmf save`; `gitvmf merge --abort` gives up and puts the files back as they were.

## `gitvmf tag`

```
gitvmf tag [list] [--json]
gitvmf tag new <name> [<version>] [-m <message>]
gitvmf tag delete <name>
```

A tag is a lasting name for one version, such as `v1.0` for a release or `playtest-3`. `gitvmf tag` lists the tags, newest first. `new` names the last saved version (or another one) and records who made the tag and the message (default: the tag name). Tags can be used anywhere a version is expected, for example `gitvmf diff v1.0`. `delete` removes the name; the version itself is kept.

## `gitvmf assets`

```
gitvmf assets [check] [--json]
gitvmf assets scan [--json]
gitvmf assets pull [--json]
```

Finds every material, texture, model and sound the maps need and tells custom, stock and missing ones apart (see [assets.md](assets.md)).

`scan` writes `gitvmf.lock` and prints how many assets of each kind were found, then the missing ones with what needs them. `check` (the default) changes nothing: it lists missing assets, custom assets that changed since `gitvmf.lock` was written or are not in it yet, and lock entries no map needs anymore, and fails (exit code 1) when something is missing or the lock is out of date. Both warn when the game is not installed, since stock assets cannot be recognized then. With `--json`, `scan` prints every asset and `check` prints the lists.

`pull` downloads the custom assets stored with Git LFS for the current version (`lfs` asset mode only; in `local` mode the assets are not on the server), then checks them like `check`.

## `gitvmf compile`

```
gitvmf compile [--profile <name>] [--map <path>]... [--cubemaps | --no-cubemaps] [--quiet] [--json]
```

Compiles the maps listed in `project.maps` (or the ones given with `--map`) for the project's game: vbsp, then vvis, then vrad, each with `-game <game folder>` and the options of the compile profile (see [config.md](config.md)). Without `--profile`, the `fast` profile is used, else `final`, else the first one defined. The compiled map (`.bsp`) is written next to the map source and is never saved in history.

The compilers' output is shown as it comes, with problems in color; `--quiet` shows only the step headers and the problems. Each map ends with one line: `OK` with the compiled map and the time taken, `LEAK` with the pointfile to load in Hammer (Map > Load Pointfile) to find the hole, or `FAILED` with the step that failed and its last output lines. Missing materials, missing models and errors found in the output are listed after it. A failed step or a leak stops that map. The command exits with code 1 when a map did not compile.

When the profile has `pack = true`, the custom assets the map needs (see [assets.md](assets.md)) are packed into the compiled map with bspzip; missing assets are noted.

Cubemaps are **experimental**: with `--cubemaps` (or `cubemaps = true` in the profile), the compiled map is copied to the game's `maps` folder and the game is started with `-buildcubemaps`, which builds them and quits; the map is then copied back. The game program is found in the game folder or set with `gitvmf config user set games.<id>.game_exe <path>`. `--no-cubemaps` skips them.

## `gitvmf release`

```
gitvmf release <version> [--profile <name>] [--readme <file>] [--cubemaps | --no-cubemaps] [--quiet] [--json]
```

Publishes a version of the maps. The version is three numbers such as `1.0.0`, optionally followed by a suffix such as `-beta.1` (a leading `v` is accepted). The release:

1. refuses to start with unsaved changes or when the tag `v<version>` exists,
2. compiles every map with the `final` profile (or `--profile`) and stops, without saving or tagging anything, when a map does not compile cleanly: a failed step, a leak, a missing material or model, or an error,
3. adds a section to `CHANGELOG.md` with the date and one line per version saved since the previous release (`- Faster door (46a9acc)`), and saves it as `Release v<version>`,
4. tags that version `v<version>`, with the changelog section as message,
5. writes `releases/<title>_v<version>.zip` with the compiled maps under `maps/` and, with `--readme`, the readme as `README.txt`. The `releases` folder is never saved in history.

## `gitvmf remote`

```
gitvmf remote [list] [--json]
gitvmf remote add <address> [--name <name>]
gitvmf remote remove <name>
```

Lists, adds and removes remotes: copies of the project on a server (see [remotes.md](remotes.md)). The name defaults to `origin`. Removing a remote does not touch the copy on the server.

## `gitvmf push`

```
gitvmf push [--remote <name>] [--json]
```

Sends the saved versions of the current branch, and the tags of those versions, to a remote: the one given, the one the branch used last, `origin`, or the only remote. It says when the remote already had everything, which files were not sent because they are not saved, and that custom assets stay on this computer in `local` asset mode. When the remote has versions this project does not have, push is refused: run `gitvmf pull` first.

## `gitvmf pull`

```
gitvmf pull [--remote <name>] [--json]
```

Takes the new versions of the current branch from a remote and merges them, maps object by object, exactly like `gitvmf merge` (same output, conflicts and exit code 1 when decisions are needed). It is refused while files have unsaved changes. In `lfs` asset mode the new assets are downloaded too.

## `gitvmf clone`

```
gitvmf clone <address> [<folder>]
```

Copies a project from a server into a new or empty folder (default: the last part of the address without `.git`), registers the gitvmf drivers and, in `lfs` asset mode, downloads the custom assets. It says how many custom assets the maps need that are not on this computer.

## `gitvmf export`

```
gitvmf export [<version>] [--json]
```

Writes `exports/<title>_base_<id>.zip` with the project at a version (default: the last saved one), the custom assets on this computer that match `gitvmf.lock` and `gitvmf-base.json`. Send it to someone who helps without the project history: they unzip it, work in Hammer and make a snapshot in that folder. See [gvsnap.md](gvsnap.md).

## `gitvmf snapshot`

```
gitvmf snapshot -m <message> [--from <version>] [--json]
```

Packs every file changed since the base version into `exports/<title>_<author>_<id>.gvsnap`, with a manifest. In a project the base is the last saved version (or `--from`); in an unzipped export it is the exported version. Prints the changed and deleted files.

## `gitvmf import`

```
gitvmf import <file.gvsnap> [--assets mine|theirs|both] [--json]
```

Checks the snapshot, merges its maps object by object and saves the result as a version written by the snapshot author. It is refused while files have unsaved changes or when the snapshot was made from a version the project does not have. Assets changed on both sides stop the import unless `--assets` chooses: `mine`, `theirs`, or `both` (their materials and sounds are kept under a new name). With map conflicts (exit code 1), resolve them in Hammer and run `gitvmf save`.

## `gitvmf update`

```
gitvmf update [--check]
```

Installs the latest version of gitvmf in place of the running program, after checking its signature and SHA-256 (see [releases.md](releases.md)). With `--check` it only says whether a new version exists. Besides this command, commands run by a person in a terminal check for a new version at most every 12 hours and ask whether to install it; after installing, the command runs again with the new version.

## `gitvmf config`

```
gitvmf config user [--json]
gitvmf config user get <key>
gitvmf config user set <key> <value>
gitvmf config user unset <key>

gitvmf config project [--json]
gitvmf config project get <key>
gitvmf config project set <key> <value>
gitvmf config project unset <key>
```

`config user` shows your name and email and where they come from, the git and Git LFS versions, the Steam folder and libraries, and every game found or configured with its folder and tools. Values set in `user.toml`, tools whose file is missing and the editor gitvmf will open are marked.

`config project` summarizes `gitvmf.toml`.

`get`, `set` and `unset` read and change one setting by its dotted name (`compile.final.vrad`, `games.tf.hammer`), keeping the comments in the file. Changes that would make the file invalid are refused with the reason. `get` exits with code 1 when the setting is not set. All settings are described in [config.md](config.md).
