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
