# Desktop application

`gitvmf-gui` is the desktop application of gitvmf. It does everything the command line tool does for day to day work, in one window laid out like familiar desktop git clients. It uses the same library as the command line tool, so both always behave the same; it ships with `gitvmf.exe` next to it, which git runs for the map filters and drivers of every project.

## Adding your maps

Most projects already exist before gitvmf: a folder with VMF files, sometimes years of work, sometimes already under git. File, Add a map folder (or the first choice of the start screen) turns such a folder into a project without moving anything. The dialog shows the maps it found and whether the folder already has a git history, which is kept: gitvmf adds its versions on top. It guesses the game from where the folder is (for example a `mapsrc` folder inside the HL2DM install) and refuses folders that are already part of a project, offering to open that project instead. Any Steam Source game or mod is listed on its own; a game that is not, such as a mod in another folder, is added with "Game not listed? Choose its folder" (or File > Options > Add a game) by choosing the folder with its `gameinfo.txt`.

Opening a folder that is not a project yet (File, Open project), dropping a folder on the window, or starting `gitvmf-gui <folder>` opens the project when the folder is one, and offers to add the folder otherwise.

## The window

- **Toolbar**: the current project (click to switch between recent projects, or to add, open or clone one; File, Open recent lists them too), the current branch (click to switch, create, merge or delete branches) and the sync button. The sync button shows what to do next with the server: Publish project when there is no remote yet, Publish branch, Pull with the number of new versions on the server, Push with the number of versions not sent yet, or Fetch to look for news.
- **Changes**: the files with unsaved changes. Select one to see what changed, maps object by object, with where each change is in the map (Hammer coordinates) and, for material changes, pictures of the old and new material. Copy position puts the coordinates (`x y z`) on the clipboard. Write a summary (optional; without one gitvmf writes it from the changes) and press Save. During a merge the button finishes the merge instead.
- **History**: the saved versions with author, time, branches and tags. Select one to see the files it changed and what changed in each.
- **Assets**: every material, texture, model and sound the maps need, as custom, stock or missing, with what needs it and a picture of each material and texture (hover for a larger one). Pictures are read from the project folder first, then from the game's folders and VPK archives. Update gitvmf.lock records the custom ones; in lfs mode, Download from Git LFS gets them from the server.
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

## 3D view

The header of a map's changes, in Changes and in History, switches between List and 3D. The 3D view draws the map in its newer version: added brushes and entities in green, changed ones in yellow, removed ones in red where they were, and where a moved or reshaped object was as a see-through yellow shape. The rest of the map is drawn see-through (Whole map turns it off), without tool textures such as the sky shell and nodraw faces, so the changes are visible from anywhere. Point entities are small boxes at their origin.

Drag to turn around the point you look at, drag with the right or middle button to move, scroll to zoom, and hold W, A, S, D (Q and E for down and up) to fly. Click an object to select it: the bar under the view shows what changed in it and its position, with Copy position. Double-click or press F to go to the selection (F with nothing selected shows all the changes); Previous and Next go from change to change. The view is drawn with the graphics card (wgpu); when no suitable driver is found, it says so and the list keeps working.

## Signing in

When a server asks for a sign-in, Git Credential Manager (part of Git for Windows) opens its own window. Without it, the push or pull fails with an explanation.

## Settings and updates

File, Options sets the name and email recorded with each version (the same `user.toml` the command line tool uses), the appearance and whether to check for new versions. The appearance is light, dark, or as the system (also in View, Appearance); with Follow the system the window switches when the system does. The list of recent projects is kept in `gui.json` next to `user.toml`.

At every start the application checks for a new version (unless turned off) and offers it in a banner. Update and restart downloads the release, checks its signature and SHA-256, replaces both `gitvmf-gui.exe` and `gitvmf.exe`, and starts the new version. See [releases.md](releases.md).

## Fonts

The application uses the system UI font (Segoe UI on Windows) when present, read from the system at start; it bundles no fonts.
