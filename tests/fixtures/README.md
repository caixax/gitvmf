# Test fixtures

Every file here is handcrafted for the gitvmf test suite. None of them contains game content: material, model and sound names are placeholders under `gitvmf_test/`, apart from a few tool texture names.

Round-trip tests compare raw bytes, so line endings, encodings and odd whitespace are deliberate. Git does no line ending conversion in this folder (see `.gitattributes`); do not let an editor reformat these files.

## `vmf/`

| File                 | Covers                                                          |
| -------------------- | --------------------------------------------------------------- |
| `minimal.vmf`        | Empty world, old style cordon, no cameras                       |
| `brushes.vmf`        | Box and wedge brushes, a hidden brush, a group                  |
| `displacement.vmf`   | A power 2 displacement on one face                              |
| `entities.vmf`       | Point and brush entities, connections with comma and ESC separators, a hidden entity, an overlay with side references |
| `visgroups.vmf`      | Nested visgroups, objects in several visgroups                  |
| `hammerplusplus.vmf` | Hammer++ `vertices_plus` blocks and new style `cordons`         |
| `windows1252.vmf`    | Text that is Windows-1252, not UTF-8                            |
| `formatting.vmf`     | LF line endings, byte order mark, comments, unquoted strings, blank lines, multiline values, no final newline |

All files except `formatting.vmf` use CRLF and Hammer's exact layout.
