# gitvmf

Version control for Source engine map projects made with Hammer.

> **Status: early development.** The command line tool can create projects, save versions, list and show them, and describe map changes object by object (with a visual diff map for Hammer). Opening and saving a map in Hammer without edits is not a change. Branches, tags, a per-object blame and asset tracking (stock or custom content, gitvmf.lock, local or Git LFS storage) are in place too. Maps compile with the game tools (leaks and missing content reported, custom assets packed) and releases are tagged with a changelog and an archive. Branches merge object by object, with conflicts kept in visgroups to resolve in Hammer, and helpers without the project history can send their work back as a snapshot file that is merged the same way. Projects can be shared through GitHub, Forgejo or any git server with push, pull and clone, with assets through Git LFS. Releases are published by hand with a signed manifest, and the command line tool offers to update itself. The desktop application covers day to day work in a window laid out like familiar git clients.

## Why

Mappers who work on the same map have no good way to track changes, collaborate or ship versions. Plain git on VMF files gives noisy line diffs, broken merges and no understanding of the materials, models and sounds a map depends on. gitvmf understands maps and keeps git out of the way.

## Planned features

- **Semantic diffs**: changes described per object, for example "solid 1234 moved +64 X" or "entity func_door 'door_spawn' keyvalue speed 100 -> 150".
- **Visual diffs**: a generated VMF that opens in Hammer with added, modified and removed objects grouped in visgroups.
- **Three-way merge per object**: id collisions are renumbered and conflicts are placed in visgroups, so they can be resolved inside Hammer.
- **History, branches and blame** per entity and per brush.
- **Asset tracking**: find custom materials, models and sounds, resolve their dependencies, tell stock content from custom content and warn about missing files.
- **Snapshots**: send your changes as a single `.gvsnap` file and merge them into the main project, no server needed.
- **Remotes**: push and pull to any git host (GitHub, Forgejo, Gitea), with binary assets in Git LFS.
- **Compile and release**: run compile profiles, detect leaks and errors, pack custom content into the BSP, tag the version and build a release zip with a changelog.
- A command line tool first, then a native desktop application. Source first, GoldSrc later.

## Quick start

```sh
gitvmf init --game hl2mp        # turn the current folder into a project
gitvmf status                   # what changed since the last saved version
gitvmf diff                     # the changes, object by object
gitvmf save -m "Faster doors"   # save them as a new version
gitvmf log                      # the saved versions
gitvmf blame door_main          # who changed this entity, and when
gitvmf branch new lights --switch
gitvmf merge lights              # merge a branch, object by object
gitvmf export                    # zip the project for a helper
gitvmf snapshot -m "New room"    # (helper) pack the changes into a .gvsnap file
gitvmf import kz_cave_alex_3f2a9c1.gvsnap
gitvmf remote add https://github.com/you/kz_cave.git
gitvmf push                      # send your versions to the server
gitvmf pull                      # take the others' work, merged object by object
gitvmf clone https://github.com/you/kz_cave.git
gitvmf assets scan               # find the materials, models and sounds the maps need
gitvmf compile                   # vbsp, vvis and vrad with the fast profile
gitvmf release 1.0.0            # compile, changelog, tag and archive
gitvmf config user              # your name, Steam, games and tools found
gitvmf config user set name "Your Name"
```

See [docs/cli.md](docs/cli.md) for every command and [docs/config.md](docs/config.md) for every setting.

## Installing

On Windows, download `gitvmf-gui-setup.exe` from the [releases page](https://github.com/caixax/gitvmf/releases) for the desktop application with the command line tool (no administrator rights needed), or `gitvmf-gui-portable.zip` to unzip anywhere. For the command line tool alone, download `gitvmf.exe` (Windows) or `gitvmf-linux-x64` (Linux) and put it in a folder on your `PATH`. gitvmf needs `git` (and `git-lfs` for projects that store assets with Git LFS). It offers to update itself when a new version is released; see [docs/releases.md](docs/releases.md).

## Building

You need a recent stable [Rust](https://www.rust-lang.org/tools/install) toolchain and `git`.

```sh
cargo build --release
```

The binaries end up in `target/release/`: `gitvmf` (command line) and `gitvmf-gui` (desktop application, see [docs/gui.md](docs/gui.md)).

## Repository layout

| Path                 | Contents                                                   |
| -------------------- | ---------------------------------------------------------- |
| `crates/gitvmf-vmf`  | VMF (KeyValues) lexer, parser, writer and typed model      |
| `crates/gitvmf-core` | Project model, config, normalize, diff, merge, assets, compile, snapshots |
| `crates/gitvmf-vcs`  | Version control abstraction and git backend                |
| `crates/gitvmf-cli`  | The `gitvmf` command line tool                             |
| `crates/gitvmf-gui`  | The `gitvmf-gui` desktop application                       |
| `docs/`              | Design notes and file format documentation                 |
| `packaging/`         | Windows installer script (NSIS)                            |
| `scripts/`           | Release manifest and signing scripts                       |

## Development

Every change must pass these checks, which also run in CI on Windows and Linux:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/), for example `feat(vmf): parse solids and sides with stable ids`.

## License

Not decided yet.
