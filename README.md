<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-white.svg">
    <img src="docs/images/logo-black.svg" alt="gitvmf logo, a hammer" width="112">
  </picture>
</p>

<h1 align="center">gitvmf</h1>

<p align="center"><strong>Version control for Source engine maps made with Hammer.</strong></p>

<p align="center">See what changed in a map object by object, merge the work of several mappers without breaking it, track every custom asset, and ship versions. Git does the work underneath; you never have to type a git command.</p>

<p align="center">
  <a href="https://github.com/caixax/gitvmf/actions/workflows/ci.yml"><img src="https://github.com/caixax/gitvmf/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/caixax/gitvmf/releases"><img src="https://img.shields.io/github/v/release/caixax/gitvmf?include_prereleases&label=release" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-informational" alt="Platforms: Windows and Linux">
  <img src="https://img.shields.io/badge/engine-Source-orange" alt="Engine: Source">
  <img src="https://img.shields.io/badge/made%20with-Rust-dea584?logo=rust" alt="Made with Rust">
  <img src="https://img.shields.io/badge/status-early%20development-yellow" alt="Status: early development">
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/changes-dark.png">
    <img src="docs/images/changes-light.png" alt="The gitvmf window showing the unsaved changes of a map, object by object" width="900">
  </picture>
</p>

> **Early development.** Everything below works end to end, but expect rough edges and keep a backup of your maps while you try it.

## Why

Mappers who work on the same map have no good way to track changes, work together or ship versions. Plain git on VMF files gives noisy line diffs, merges that break the map, and no idea of the materials, models and sounds a map needs. gitvmf understands maps: it compares and merges them object by object, keeps Hammer's editor noise (cameras, view settings) out of the history, and knows which content is yours and which ships with the game.

## Features

- **Changes object by object**: "entity 6 func_door 'door_main': speed 150 -> 175", "solid 1234: moved +64 X from (0 0 32) to (64 0 32)", material changes per side, outputs, visgroups. Each change says where it is in the map, ready to copy. Opening and saving a map in Hammer without edits is not a change.
- **3D view of changes**: added brushes green, removed red, changed yellow, where moved ones were see-through, with an orbit and fly camera and click to see what changed.
- **Visual diffs in Hammer**: a generated map with added, changed and removed objects in their own visgroups.
- **Merges that keep maps valid**: branches, pulls and snapshots merge per object, renumber colliding ids, combine different keyvalues of the same entity, and put real conflicts in visgroups to resolve in Hammer. Never text conflict markers.
- **History, branches, tags and blame** per entity and per brush.
- **Assets**: every material, texture, model and sound the maps need, followed through VMT and MDL files, told apart as stock (in the game's VPKs) or custom, with missing files reported and hashes in `gitvmf.lock`. Material previews read from the project or the game's VPKs. Keep them local or store them with Git LFS.
- **Any Source game**: Half-Life 2 and its episodes, HL2DM, CS:S, DoD:S, TF2, Portal 1 and 2, Left 4 Dead 1 and 2, Garry's Mod, Black Mesa, Momentum Mod and more are found in the Steam libraries, together with every other installed Source game and sourcemod. Others are added by choosing their folder.
- **Compile and release**: vbsp, vvis and vrad profiles with leak and missing content detection, custom content packed into the BSP, then a tagged release archive with a changelog.
- **Work together, with or without a server**: push and pull through GitHub, Forgejo or Gitea, or send a single `.gvsnap` snapshot file that is merged on import.
- **Bring your existing maps**: point gitvmf at the folder you already have. Nothing is moved, and an existing git history is kept.
- **Desktop application and command line tool**: a window laid out like familiar git clients, with light and dark modes, and a scriptable `gitvmf` command. Both update themselves from signed releases.

Planned: GoldSrc (`.map`, `.rmf`, WAD) support.

## Screenshots

| History, dark mode | Assets |
| ------------------ | ------ |
| ![The history of a map project in dark mode, with the changes of one version](docs/images/history-dark.png) | ![The assets a map needs, as custom, stock or missing](docs/images/assets-light.png) |

| 3D view of a change |
| ------------------- |
| ![Added, removed and changed brushes of a map in 3D, with a selected brush and where a moved brush was](docs/images/viewer-dark.png) |

## Install

On Windows, download `gitvmf-gui-setup.exe` from the [releases page](https://github.com/caixax/gitvmf/releases) for the desktop application with the command line tool (no administrator rights needed), or `gitvmf-gui-portable.zip` to unzip anywhere. For the command line tool alone, download `gitvmf.exe` (Windows) or `gitvmf-linux-x64` (Linux) and put it in a folder on your `PATH`.

gitvmf needs [git](https://git-scm.com/downloads) (and `git-lfs` for projects that store assets with Git LFS). It offers to update itself when a new version is released; see [docs/releases.md](docs/releases.md).

## Getting started

In the desktop application, choose **Add a map folder** and pick the folder with your VMF files, or drop it on the window. Then edit the map in Hammer as usual: the changes show up in the window, and **Save** keeps them as a new version. See [docs/gui.md](docs/gui.md).

From the command line:

```sh
gitvmf init --game hl2mp        # turn the current folder into a project
gitvmf status                   # what changed since the last saved version
gitvmf diff                     # the changes, object by object
gitvmf save -m "Faster doors"   # save them as a new version
gitvmf log                      # the saved versions
gitvmf blame door_main          # who changed this entity, and when
gitvmf branch new lights --switch
gitvmf merge lights             # merge a branch, object by object
gitvmf remote add https://github.com/you/kz_cave.git
gitvmf push                     # send your versions to the server
gitvmf pull                     # take the others' work, merged object by object
gitvmf clone https://github.com/you/kz_cave.git
gitvmf export                   # zip the project for a helper
gitvmf snapshot -m "New room"   # (helper) pack the changes into a .gvsnap file
gitvmf import kz_cave_alex_3f2a9c1.gvsnap
gitvmf assets scan              # find the materials, models and sounds the maps need
gitvmf compile                  # vbsp, vvis and vrad with the fast profile
gitvmf release 1.0.0            # compile, changelog, tag and archive
gitvmf config user              # your name, Steam, games and tools found
```

## Documentation

| Document | Contents |
| -------- | -------- |
| [gui.md](docs/gui.md) | The desktop application |
| [cli.md](docs/cli.md) | Every command, option and exit code |
| [config.md](docs/config.md) | Every setting of `gitvmf.toml` and `user.toml` |
| [remotes.md](docs/remotes.md) | Working through GitHub, Forgejo or Gitea |
| [merge.md](docs/merge.md) | How maps are merged and conflicts resolved |
| [assets.md](docs/assets.md) | Asset tracking, stock and custom content, storage modes |
| [gvsnap.md](docs/gvsnap.md) | Exports and snapshot files |
| [releases.md](docs/releases.md) | Releases, updates and their verification |
| [docs/](docs/README.md) | Everything else: formats, architecture, the VMF model |

## Building

You need a recent stable [Rust](https://www.rust-lang.org/tools/install) toolchain and `git`.

```sh
cargo build --release
```

The binaries end up in `target/release/`: `gitvmf` (command line) and `gitvmf-gui` (desktop application).

## Repository layout

| Path                 | Contents                                                   |
| -------------------- | ---------------------------------------------------------- |
| `crates/gitvmf-vmf`  | VMF (KeyValues) lexer, parser, writer and typed model      |
| `crates/gitvmf-core` | Project model, config, normalize, diff, merge, assets, compile, snapshots, updates |
| `crates/gitvmf-vcs`  | Version control abstraction and git backend                |
| `crates/gitvmf-cli`  | The `gitvmf` command line tool                             |
| `crates/gitvmf-gui`  | The `gitvmf-gui` desktop application                       |
| `docs/`              | Design notes, file formats, images                         |
| `packaging/`         | Windows installer script (NSIS)                            |
| `scripts/`           | Release manifest and signing scripts                       |

## Development

Every change must pass these checks, which also run in CI on Windows and Linux:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The screenshots above are rendered offscreen from a demo project; see `crates/gitvmf-gui/src/screenshots.rs`. Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/), for example `feat(vmf): parse solids and sides with stable ids`.

## License

Not decided yet.
