# gitvmf documentation

Design notes and file format references. Documents are added as the features they describe are implemented.

| Document                             | Contents                                       |
| ------------------------------------ | ---------------------------------------------- |
| [architecture.md](architecture.md)   | Crates, dependency rules and coding policies   |
| [vmf.md](vmf.md)                     | VMF model, lossless rules, typed views, ids, geometry |
| [config.md](config.md)               | Every setting of `gitvmf.toml` and `user.toml`, and how detection works |
| [cli.md](cli.md)                     | Commands, options, exit codes and JSON output |

Planned:

- `diff-json.md`: the JSON schema of semantic diff output.
- `id-references.md`: keyvalues that refer to solid, side or entity ids, used when merges renumber ids.
- `gvsnap.md`: the `.gvsnap` snapshot file format.
- `remotes.md`: setting up GitHub and self-hosted Forgejo remotes.
