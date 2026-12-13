# Desktop application

`gitvmf-gui` is the desktop application of gitvmf. It does everything the command line tool does for day to day work, in one window laid out like familiar desktop git clients. It uses the same library as the command line tool, so both always behave the same; it ships with `gitvmf.exe` next to it, which git runs for the map filters and drivers of every project.

## The window

- **Toolbar**: the current project (click to switch between recent projects, or to create, open or clone one), the current branch (click to switch, create, merge or delete branches) and the sync button. The sync button shows what to do next with the server: Publish project when there is no remote yet, Publish branch, Pull with the number of new versions on the server, Push with the number of versions not sent yet, or Fetch to look for news.
- **Changes**: the files with unsaved changes. Select one to see what changed, maps object by object. Write a summary (optional; without one gitvmf writes it from the changes) and press Save. During a merge the button finishes the merge instead.
- **History**: the saved versions with author, time, branches and tags. Select one to see the files it changed and what changed in each.
- **Assets**: every material, texture, model and sound the maps need, as custom, stock or missing, with what needs it. Update gitvmf.lock records the custom ones; in lfs mode, Download from Git LFS gets them from the server.
- **Build**: compile with a profile (and optionally cubemaps) with the live output of each tool, problems highlighted, and a result per map; release a version with a changelog and an archive.

The File menu also exports the project for a helper, makes a snapshot and imports one. When assets changed both in the project and in the snapshot, a dialog asks whether to keep yours, take theirs or keep both. Conflicting objects of a merge, a pull or an import stay in the maps in the visgroups `gitvmf_conflict_ours` and `gitvmf_conflict_theirs`; a banner explains how to finish or abandon the merge.

The project is read again when the window gets the focus back, so changes saved in Hammer show up right away. All work with the project, git and servers runs in the background; the window never freezes.

| Shortcut | Action |
| -------- | ------ |
| Ctrl+1 to Ctrl+4 | Changes, History, Assets, Build |
| Ctrl+O | Open a project |
| Ctrl+Shift+N | New branch |
| Ctrl+P | Push |
| Ctrl+Shift+P | Pull |
| F5 | Read the project again |

## Signing in

When a server asks for a sign-in, Git Credential Manager (part of Git for Windows) opens its own window. Without it, the push or pull fails with an explanation.

## Settings and updates

File, Options sets the name and email recorded with each version (the same `user.toml` the command line tool uses) and whether to check for new versions. The list of recent projects is kept in `gui.json` next to `user.toml`.

At every start the application checks for a new version (unless turned off) and offers it in a banner. Update and restart downloads the release, checks its signature and SHA-256, replaces both `gitvmf-gui.exe` and `gitvmf.exe`, and starts the new version. See [releases.md](releases.md).

## Fonts

The application uses the system UI font (Segoe UI on Windows) when present, read from the system at start; it bundles no fonts.
