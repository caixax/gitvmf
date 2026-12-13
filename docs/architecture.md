# Architecture

gitvmf is a Cargo workspace. All logic lives in libraries; the command line tool and the desktop application are thin frontends over `gitvmf-core`.

## Crates

| Crate         | Kind    | Responsibility                                                    |
| ------------- | ------- | ----------------------------------------------------------------- |
| `gitvmf-vmf`  | library | KeyValues/VMF lexer, parser, lossless writer, typed model, geometry helpers |
| `gitvmf-vcs`  | library | `Vcs` trait and a backend that drives the system `git` and `git-lfs` |
| `gitvmf-core` | library | Project model, configuration, normalization, diff, merge, assets, compile, snapshots |
| `gitvmf-cli`  | binary  | `gitvmf`, the command line tool                                   |
| `gitvmf-gui`  | binary  | `gitvmf-gui`, the native desktop application                      |

## Dependency rules

```
gitvmf-cli ---.
              +--> gitvmf-core --+--> gitvmf-vmf
gitvmf-gui ---'                  '--> gitvmf-vcs
```

- `gitvmf-vmf` and `gitvmf-vcs` do not depend on any other gitvmf crate.
- Frontends only talk to `gitvmf-core`. If a frontend needs something from a lower crate, `gitvmf-core` exposes it.
- Nothing in a library prints to stdout or stderr. Libraries return values and errors; frontends decide how to present them.

## Inside `gitvmf-core`

| Module      | Responsibility |
| ----------- | -------------- |
| `config`    | `gitvmf.toml` and `user.toml`: parsing, validation, comment-preserving edits |
| `detect`    | Steam, libraries, installed games, Hammer and compilers, with user overrides |
| `normalize` | The stored form of maps: editor state removed, remembered per computer, put back on checkout |
| `diff`      | Object by object differences between two maps, their text and JSON forms, visual diff maps |
| `scene`     | The 3D picture of a map change: triangles per brush and entity marked added, removed, changed, unchanged or where a moved object was, and picking by ray |
| `filters`   | What the git clean and smudge filters and the diff driver do |
| `project`   | Creating and opening projects, status, save, log, show and compare, the git driver setup and the managed `.gitignore` and `.gitattributes` blocks |
| `Session`   | Per-run context: user settings, git and detection, each looked up on first use |

The history is reached through the `Vcs` trait of `gitvmf-vcs`. Its git backend runs the system `git` with English messages and no prompts, and turns common failures into messages for mappers. Tests give it an empty global git config so the machine settings never leak in.

## Policies

- **Errors**: `thiserror` types in libraries, `anyhow` only in binaries. Messages are written for mappers, not programmers: say what went wrong and what to do about it.
- **Logging**: `tracing`. The command line tool shows warnings by default, debug output with `--verbose`, and the `GITVMF_LOG` environment variable overrides the filter.
- **Platforms**: Windows is the primary target because Hammer only runs there. Core and the command line tool must also build and pass tests on Linux. Paths are handled with `std::path` and never assume a separator.
- **Unsafe code** is denied workspace-wide. Any exception needs a local `#[allow(unsafe_code)]` with a comment explaining why it is needed.
- **Test fixtures** are handcrafted minimal files. No game content (Valve maps, textures, models) is ever committed.
- **Line endings**: the repository stores text with LF. Map sources and test fixtures are excluded from line ending conversion so round-trip tests can compare raw bytes.
