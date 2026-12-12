# gitvmf

Version control for Source engine map projects made with Hammer.

> **Status: early development.** Nothing is usable by mappers yet. The VMF library (lossless parsing and writing, typed access, brush geometry) is in place; the command line tool builds and runs but has no commands so far.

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

## Building

You need a recent stable [Rust](https://www.rust-lang.org/tools/install) toolchain and `git`.

```sh
cargo build --release
```

The binaries end up in `target/release/`: `gitvmf` (command line) and `gitvmf-gui` (desktop, placeholder for now).

## Repository layout

| Path                 | Contents                                                   |
| -------------------- | ---------------------------------------------------------- |
| `crates/gitvmf-vmf`  | VMF (KeyValues) lexer, parser, writer and typed model      |
| `crates/gitvmf-core` | Project model, config, normalize, diff, merge, assets, compile, snapshots |
| `crates/gitvmf-vcs`  | Version control abstraction and git backend                |
| `crates/gitvmf-cli`  | The `gitvmf` command line tool                             |
| `crates/gitvmf-gui`  | The `gitvmf-gui` desktop application                       |
| `docs/`              | Design notes and file format documentation                 |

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
