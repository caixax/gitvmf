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
2. adds gitvmf's managed blocks to `.gitignore` (compiled maps, compiler output, autosaves) and `.gitattributes` (map sources stored byte for byte); lines outside the blocks are kept,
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
gitvmf log [<file>] [-n <count>] [--json]
```

Lists the saved versions, newest first: short id, date, author and message. With a file, only the versions that changed it. With `--json`, each version has `id`, `short`, `parents`, `author`, `email`, `date` (`YYYY-MM-DD HH:MM` in the author's time zone), `timestamp` (seconds since 1970), `summary` and `body`.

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
  ~ solid 23: moved +64 X
  ~ solid 24: material TOOLS/TOOLSNODRAW -> DEV/DEV_MEASUREGENERIC01B on 2 sides
  + solid 45, (0 0 0) to (128 64 32)
  - solid 12, (256 0 0) to (320 64 64)
  ~ entity 7 func_door 'door_spawn': speed 100 -> 150; new output OnFullyOpen > relay.Trigger
      ~ solid 8: moved +16 Z
  - entity 9 ambient_generic 'alarm' at (64 -64 32)
materials/cave/rock.vtf (new, asset)
```

`+` is added (green in a terminal), `-` removed (red), `~` changed (yellow). Solids of a brush entity are listed under it. With `--json` the result is printed in the [diff JSON format](diff-json.md).

With `--vmf <file>`, gitvmf writes a map that opens in Hammer instead: the newer version with the changed objects in the visgroups `gitvmf_added`, `gitvmf_modified` and `gitvmf_removed`, colored green, yellow and red, and the removed objects copied back so they can be seen. When several maps changed, choose one with `--map <path>`.

Plain `git diff` in a project uses the same object by object description.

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
