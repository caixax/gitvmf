# Configuration

gitvmf reads two files:

| File          | Where                            | Saved in history | Purpose                                   |
| ------------- | -------------------------------- | ---------------- | ----------------------------------------- |
| `gitvmf.toml` | the project folder               | yes, shared      | What the project is and how to build it   |
| `user.toml`   | your user config folder          | no               | Who you are and where your games are      |

Both are [TOML](https://toml.io). Unknown settings, wrong types and syntax errors are reported with the line and column. Values are then checked: **errors** stop gitvmf from working with the project until they are fixed, **warnings** point at likely mistakes. `gitvmf config user` and `gitvmf config project` show both kinds.

Settings can be changed with a text editor or from the command line, which keeps comments and refuses changes that would make the file invalid:

```sh
gitvmf config project set compile.final.vrad "-final -hdr"
gitvmf config project get project.maps
gitvmf config user set games.hl2mp.hammer "D:\Steam\steamapps\common\Half-Life 2 Deathmatch\bin\x64\hammerplusplus.exe"
gitvmf config user unset games.hl2mp.hammer
```

`set` reads the value as TOML when that makes sense (`true`, `16`, `["a.vmf", "b.vmf"]`) and as text otherwise, so paths and options need no extra quotes.

## `gitvmf.toml`

`gitvmf init` writes this file with comments. Full example:

```toml
[project]
title = "kz_cave"
game = "hl2mp"
maps = ["mapsrc/kz_cave.vmf"]

[assets]
mode = "local"
ignore_stock = true
# lfs_url = "https://forgejo.example.com/user/kz_cave.git/info/lfs"

[normalize]
cordons = "local"

[compile.final]
vbsp = "-low"
vvis = "-final"
vrad = "-final -hdr -StaticPropLighting"
pack = true
cubemaps = false

[compile.fast]
vvis = "-fast"
vrad = "-fast"
```

### `[project]`

| Setting | Type          | Default  | Meaning |
| ------- | ------------- | -------- | ------- |
| `title` | text          | required | Project name, used in release file names such as `kz_cave_v1.0.zip`. It must work as a Windows file name: no `< > : " / \ \| ? *`, no leading or trailing space, no trailing dot, not a reserved name such as `CON`. |
| `game`  | text          | required | The game folder name, the folder that holds `gameinfo.txt`: `hl2mp`, `cstrike`, `tf` and so on. Letters, digits, `-` and `_` only. |
| `maps`  | list of paths | `[]`     | Maps to compile, relative to the project folder, with `/` separators (a `\` works but gives a warning). Each must end in `.vmf`, stay inside the project and appear once. Other `.vmf` files, such as instances, are saved too but not compiled on their own. A listed map that does not exist is a warning. |

### `[assets]`

| Setting        | Type    | Default   | Meaning |
| -------------- | ------- | --------- | ------- |
| `mode`         | text    | `"local"` | Where custom assets (materials, models, sounds) are stored. `local`: they stay on each computer (their folders are ignored) and only their list, `gitvmf.lock`, is saved. `lfs`: binary assets are saved with Git LFS, which must be installed. `store`: an external content store, not available yet (an error for now). See [assets.md](assets.md). |
| `ignore_stock` | boolean | `true`    | Leave assets the game ships out of `gitvmf.lock`. |
| `lfs_url`      | text    | none      | Git LFS server, when it is not the main remote; gitvmf writes it to `.lfsconfig`. Must start with `https://` or `http://`; only used when `mode = "lfs"` (a warning otherwise). |

### `[normalize]`

What counts as editor state: data Hammer changes on every save that is not stored in history (see [storage.md](storage.md)). The save counter, editor build, grid settings and cameras are always editor state.

| Setting   | Type | Default   | Meaning |
| --------- | ---- | --------- | ------- |
| `cordons` | text | `"local"` | `local`: cordons are editor state, each computer keeps its own and they are not saved. `saved`: cordons are part of the map, saved and shared. |

### `[compile.<profile>]`

Each section defines a compile profile, such as `final` or `fast`. Profile names may use letters, digits, `-` and `_`. `gitvmf compile` uses `fast` unless told otherwise (else `final`, else the first profile) and `gitvmf release` uses `final`. Options are split on spaces.

| Setting    | Type    | Default | Meaning |
| ---------- | ------- | ------- | ------- |
| `vbsp`     | text    | none    | Extra vbsp options. |
| `vvis`     | text    | none    | Extra vvis options. |
| `vrad`     | text    | none    | Extra vrad options. |
| `pack`     | boolean | `false` | Pack custom assets into the compiled map. |
| `cubemaps` | boolean | `false` | Build cubemaps after compiling (experimental). |

gitvmf passes `-game` itself; including it in the options is a warning.

## `user.toml`

Location:

| System  | Folder                                    |
| ------- | ----------------------------------------- |
| Windows | `%APPDATA%\gitvmf\config\`                |
| Linux   | `~/.config/gitvmf/` (or `$XDG_CONFIG_HOME/gitvmf/`) |
| macOS   | `~/Library/Application Support/gitvmf/`   |

The environment variable `GITVMF_CONFIG_DIR` replaces that folder, which is useful for portable setups. A missing file is the same as an empty one.

The file only holds what gitvmf cannot find on its own or what you want to override. Detected values are never written to it, so it does not go stale when games move.

```toml
name = "Your Name"
email = "you@example.com"

[steam]
path = 'D:\Steam'
libraries = ['E:\SteamLibrary']

[games.hl2mp]
hammer = 'D:\Steam\steamapps\common\Half-Life 2 Deathmatch\bin\x64\hammerplusplus.exe'

[games.mymod]
name = "My Mod"
game_dir = 'D:\Steam\steamapps\sourcemods\mymod'
bin_dir = 'D:\Steam\steamapps\common\Source SDK Base 2013 Multiplayer\bin\x64'
```

In TOML, single quotes keep backslashes as they are, which suits Windows paths. `gitvmf config user set` takes care of this for you.

| Setting           | Type          | Meaning |
| ----------------- | ------------- | ------- |
| `name`            | text          | Name recorded with each saved version. Falls back to git's `user.name`. Must not be empty. |
| `email`           | text          | Email recorded with each saved version. Falls back to git's `user.email`. A value without `@` is a warning. |
| `steam.path`      | path          | The Steam folder, when it is not found automatically. |
| `steam.libraries` | list of paths | Extra Steam library folders to search. |
| `games.<id>`      | section       | Overrides for one game. `<id>` is the game folder name (letters, digits, `-`, `_`). |
| `games.<id>.name`     | text | Display name. |
| `games.<id>.game_dir` | path | The game folder (with `gameinfo.txt`). Required for games gitvmf does not know. |
| `games.<id>.bin_dir`  | path | A folder with Hammer and the compilers; tools found there replace detected ones. |
| `games.<id>.hammer`   | path | The editor to open maps with (Hammer or Hammer++). |
| `games.<id>.vbsp`     | path | The vbsp executable. |
| `games.<id>.vvis`     | path | The vvis executable. |
| `games.<id>.vrad`     | path | The vrad executable. |
| `games.<id>.bspzip`   | path | The bspzip executable. |
| `games.<id>.game_exe` | path | The game program, used to build cubemaps. Detected in the game folder when not set. |
| `updates.check`        | true or false | Whether commands check for a new version of gitvmf (at most every 12 hours) and offer to install it. Default `true`. See [releases.md](releases.md). |
| `updates.url`          | text | Address of the release manifest, when not the official one. |

Every path must be a full path. A configured tool whose file does not exist is kept and shown as "file not found" by `gitvmf config user`.

## How detection works

1. **Steam folder**: `steam.path` if set; otherwise, on Windows, the one registered by Steam (`HKCU\Software\Valve\Steam`, then the machine wide keys) or `C:\Program Files (x86)\Steam`; on Linux `~/.local/share/Steam`, `~/.steam/steam` or the Flatpak location. Only a folder containing `steamapps` counts.
2. **Libraries**: the Steam folder plus those in `steamapps/libraryfolders.vdf` (current and old format), plus `steam.libraries`.
3. **Known games**: each known game is looked up in every library, in the folder named by its app manifest (`appmanifest_<appid>.acf`) or its default folder. It counts as installed only if `<game>/gameinfo.txt` exists.

   | Id | Game | App id | Default folder |
   | -- | ---- | ------ | -------------- |
   | `hl2` | Half-Life 2 | 220 | Half-Life 2 |
   | `episodic` | Half-Life 2: Episode One | 380 | Half-Life 2 |
   | `ep2` | Half-Life 2: Episode Two | 420 | Half-Life 2 |
   | `lostcoast` | Half-Life 2: Lost Coast | 340 | Half-Life 2 |
   | `hl1` | Half-Life: Source | 280 | Half-Life 2 |
   | `hl1mp` | Half-Life Deathmatch: Source | 360 | Half-Life 1 Source Deathmatch |
   | `hl2mp` | Half-Life 2: Deathmatch | 320 | Half-Life 2 Deathmatch |
   | `cstrike` | Counter-Strike: Source | 240 | Counter-Strike Source |
   | `dod` | Day of Defeat: Source | 300 | Day of Defeat Source |
   | `tf` | Team Fortress 2 | 440 | Team Fortress 2 |
   | `portal` | Portal | 400 | Portal |
   | `portal2` | Portal 2 | 620 | Portal 2 |
   | `portal_stories` | Portal Stories: Mel | 317400 | Portal Stories Mel |
   | `portalreloaded` | Portal Reloaded | 1255980 | Portal Reloaded |
   | `left4dead` | Left 4 Dead | 500 | left 4 dead |
   | `left4dead2` | Left 4 Dead 2 | 550 | Left 4 Dead 2 |
   | `swarm` | Alien Swarm | 630 | Alien Swarm |
   | `reactivedrop` | Alien Swarm: Reactive Drop | 563560 | Alien Swarm Reactive Drop |
   | `garrysmod` | Garry's Mod | 4000 | GarrysMod |
   | `bms` | Black Mesa | 362890 | Black Mesa |
   | `momentum` | Momentum Mod | 669270 | Momentum Mod Playtest |
   | `synergy` | Synergy | 17520 | Synergy |
   | `fof` | Fistful of Frags | 265630 | Fistful of Frags |
   | `nmrih` | No More Room in Hell | 224260 | nmrih |
   | `zps` | Zombie Panic! Source | 17500 | Zombie Panic Source |
   | `pvkii` | Pirates, Vikings and Knights II | 17570 | Pirates, Vikings, and Knights II |
   | `insurgency` | Insurgency | 222880 | insurgency2 |
   | `doi` | Day of Infamy | 447820 | dayofinfamy |
   | `neotokyosource` | NEOTOKYO | 244630 | NEOTOKYO |
   | `nucleardawn` | Nuclear Dawn | 17710 | Nuclear Dawn |
   | `dinodday` | Dino D-Day | 70000 | Dino D-Day |
   | `EZ2` | Entropy : Zero 2 | 1583720 | EntropyZero2 |

   **Other games and mods** are found too: every folder with a `gameinfo.txt` one level inside an installed app (`steamapps/common/<app>/<game>`) and every mod in `steamapps/sourcemods`. The id is the folder name and the name comes from the `game` line of `gameinfo.txt`. Extra content folders of a game (`update`, `*_dlc*`, or a folder with the same game name next to a game already found) are skipped. A mod whose folder has no engine next to it (no `bin` folder, as with sourcemods) runs on the Steam app named by `SteamAppId` in its `gameinfo.txt`, such as Source SDK Base 2013; that app's folder is used for the search paths of `gameinfo.txt` and for the tools.

   Games outside the Steam libraries are added with `games.<id>.game_dir`, or in the desktop app with File > Options > Add a game.

4. **Tools**: `hammer.exe`, `hammerplusplus.exe`, `vbsp.exe`, `vvis.exe`, `vrad.exe` and `bspzip.exe` are searched in `bin/x64`, `bin/win64` and `bin` of the game install, in that order. Tools still missing are searched in Source SDK Base 2013 (Multiplayer or Singleplayer) for the games that can use it.
5. **Editor**: a configured `hammer` wins; otherwise Hammer++ when installed, otherwise Hammer.
6. **Overrides** from `[games.<id>]` are applied last.

`gitvmf config user` prints the result.
