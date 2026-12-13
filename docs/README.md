# gitvmf documentation

Design notes and file format references. Documents are added as the features they describe are implemented.

| Document                             | Contents                                       |
| ------------------------------------ | ---------------------------------------------- |
| [architecture.md](architecture.md)   | Crates, dependency rules and coding policies   |
| [vmf.md](vmf.md)                     | VMF model, lossless rules, typed views, ids, geometry |
| [config.md](config.md)               | Every setting of `gitvmf.toml` and `user.toml`, and how detection works |
| [cli.md](cli.md)                     | Commands, options, exit codes and JSON output |
| [storage.md](storage.md)             | How maps are stored: editor state, git filters and drivers |
| [diff-json.md](diff-json.md)         | The JSON format of differences between versions |
| [assets.md](assets.md)               | Asset references, stock and custom content, gitvmf.lock, storage modes |
| [merge.md](merge.md)                 | How maps are merged object by object and how conflicts are resolved |
| [id-references.md](id-references.md) | Ids that merges may change and the places that refer to them |
| [gvsnap.md](gvsnap.md)               | Exports and the `.gvsnap` snapshot format, and how imports work |
| [remotes.md](remotes.md)             | Working through GitHub, Forgejo or Gitea: push, pull, clone, sign-in, LFS |
| [releases.md](releases.md)           | Release files, automatic updates and their verification, publishing a release |
| [gui.md](gui.md)                     | The desktop application: window, views, shortcuts, sign-in, updates |
