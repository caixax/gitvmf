# How maps are stored

gitvmf keeps history with git, but mappers never need to know. This page explains what gitvmf sets up so that history only records real changes.

## Editor state is not stored

Hammer rewrites some data on every save that says nothing about the map. gitvmf calls it editor state and removes it before a map is stored:

- the save counter (`mapversion`, in `versioninfo` and in the world) and the editor build (`editorbuild`),
- the grid settings (`viewsettings`),
- the camera positions (`cameras`),
- the cordons (`cordon` and `cordons`), unless the project sets `[normalize] cordons = "saved"` (see [config.md](config.md)).

Nothing else changes. Objects are never reordered, and every other byte (whitespace, line endings, number formatting, unknown blocks) stays as Hammer wrote it. Opening a map and saving it without edits therefore produces no change.

## Each mapper keeps their editor state

The removed editor state is not thrown away. It is remembered per map on each computer, in `.git/gitvmf/editor-state/`, and put back whenever gitvmf or git writes the map to disk (for example when switching versions). When the stored map is the same as the one the state came from, the result is identical to the original file, byte for byte. When the map changed in between, the state goes back to the same places as far as possible. A fresh copy of a project simply starts without cameras and with Hammer's default grid.

## The git setup

`gitvmf init` and every later command make sure the project has this setup:

- `.gitattributes` holds a block managed by gitvmf: `*.vmf -text filter=gitvmf diff=gitvmf merge=gitvmf`. Map sources are never converted between line endings, go through the gitvmf filter when stored and written, are compared with the gitvmf diff driver and merged object by object with the gitvmf merge driver (see [merge.md](merge.md)). Lines outside the block are left alone; an outdated block is replaced with a notice.
- `.gitignore` holds a managed block that keeps compiled maps (`.bsp`), compiler output (`.lin`, `.prt`, `.log`), Hammer backups (`.vmx`), autosaves, and the `releases/` and `exports/` folders written by gitvmf out of history.
- The repository settings (`.git/config`, which is never shared) register the drivers: `filter.gitvmf.clean`, `filter.gitvmf.smudge`, `diff.gitvmf.command` and `merge.gitvmf.driver`, all running the gitvmf program with its full path. Because these settings are not part of history, every gitvmf command checks them and fixes them when they are missing or point to a gitvmf that moved.

The filters never lose data: if a map cannot be read, it is stored or written unchanged and a warning is printed. The filter is not marked as required, so a computer without gitvmf can still read the history (maps then simply come without editor state).

## Git and file sizes

Git normally decides that a file changed when its size changed, without running the filter. A map saved again by Hammer often changes size (a camera moved), so plain git would call it modified even though the stored form is the same, and would refuse to switch versions over it. `gitvmf status` checks such files through the filter, leaves out the ones whose stored form did not change, and refreshes what git knows about them so plain git agrees afterwards.
