# Exports and snapshots

Exports and snapshots let people work on a map together without a server: the project owner sends an export, a helper works in it and sends back a snapshot, and the owner imports it. Both files are ordinary zip archives. They are written to the `exports/` folder of the project, which is kept out of history.

## Export: `<title>_base_<id>.zip`

Made by `gitvmf export [version]`. It holds every file of the project at that version (default: the last saved one), the custom assets on this computer that match `gitvmf.lock` (in `local` asset mode they are not in history), and `gitvmf-base.json`:

```json
{
  "format": 1,
  "revision": "3f2a9c1e...",
  "title": "kz_cave",
  "created": 1765584000,
  "files": [
    { "path": "mapsrc/kz_cave.vmf", "sha256": "9b1d...", "size": 48211 }
  ]
}
```

| Field | Meaning |
| ----- | ------- |
| `format` | Format version, currently 1. |
| `revision` | Full id of the exported version. |
| `title` | Project title. |
| `created` | When the export was made, in seconds since 1970 (UTC). |
| `files` | Every exported file: path relative to the project (with `/`), SHA-256 in lowercase hex, size in bytes. Maps are stored as saved (without editor state). |

## Snapshot: `<title>_<author>_<id>.gvsnap`

Made by `gitvmf snapshot -m "message"`, either in a project with history (changes since the last saved version, or since `--from <version>`) or in an unzipped export (changes since the export, read from `gitvmf-base.json`). `<author>` is the author name in lowercase with other characters replaced by `_`, and `<id>` the short id of the base version.

The archive holds `manifest.json` and, under `files/`, the full contents of every changed or new file: maps (stored without editor state), other project files, and custom assets in the asset folders (`materials`, `models`, `sound`, ...). Compiler output, autosaves, `exports/` and `releases/` are never included.

```json
{
  "format": 1,
  "base": "3f2a9c1e...",
  "title": "kz_cave",
  "author": { "name": "Alex", "email": "alex@example.com" },
  "message": "Faster door, new texture",
  "created": 1765590000,
  "files": [
    { "path": "mapsrc/kz_cave.vmf", "sha256": "77c0...", "size": 48302 },
    { "path": "materials/kz_cave/door.vmt", "sha256": "1e5a...", "size": 61 }
  ],
  "deleted": []
}
```

| Field | Meaning |
| ----- | ------- |
| `format` | Format version, currently 1. A gitvmf that finds a newer format refuses the file and asks to be updated. |
| `base` | Full id of the version the work started from. |
| `title` | Project title. |
| `author` | Who made the changes; the imported version is written in their name. |
| `message` | What the changes are; becomes the message of the imported version. |
| `created` | When the snapshot was made, in seconds since 1970 (UTC). |
| `files` | Changed and new files, stored as `files/<path>`, with SHA-256 and size. |
| `deleted` | Files deleted since the base version (optional, default empty). |

## Import

`gitvmf import <file.gvsnap> [--assets mine|theirs|both]`:

1. Reads the manifest and checks every file against its SHA-256; paths that leave the project are refused.
2. Checks that the base version exists in the project and that there are no unsaved changes.
3. Merges each map object by object (base from history, ours the current version, theirs from the snapshot), as described in [merge.md](merge.md).
4. Takes other files and deletions when only the snapshot changed them; when both sides changed one, ours is kept and reported.
5. Assets changed both here and in the snapshot stop the import with a list, unless `--assets` says what to do: `mine` keeps ours, `theirs` takes the snapshot's, `both` keeps the snapshot's materials (`.vmt`) and sounds under a name with the author as suffix (`door_alex.vmt`) and points the objects the snapshot changed at it; other kinds keep ours.
6. Without map conflicts, saves the result as a version written by the snapshot author. With conflicts nothing is saved: resolve them in Hammer using the conflict visgroups, then run `gitvmf save`.
