# VMF model (`gitvmf-vmf`)

`gitvmf-vmf` reads and writes Valve Map Format files. Its main promise: **parsing a file and writing it back without changes gives the same bytes.** Everything else in gitvmf (normalization, diff, merge) builds on that.

## Layers

1. **Generic tree**: `Document`, `Item`, `Block`, `KeyValue`. A document is a list of items; an item is either a `"key" "value"` pair or a `name { ... }` block. Order, duplicate keys and unknown blocks are kept exactly as in the file. This tree is the single source of truth.
2. **Typed views**: `World`, `Solid`, `Side`, `Entity`, `Editor`, and so on. A view borrows one block of the tree and reads fields on demand. Views never copy or change data; to edit, change the tree through `Block` (every view has `block()`).
3. **Helpers**: id summary and id problems, brush geometry.

## Text format accepted

- Quoted strings: everything between two `"` characters, including newlines, braces and `//`. There are no escape sequences, so a value can never contain `"`.
- Unquoted strings: run until whitespace, `"`, `{` or `}`.
- `{` and `}` open and close blocks. A string followed by `{` is a block name; a string followed by another string is a key-value pair.
- `//` starts a comment that runs to the end of the line (only where a token could start; inside an unquoted string it is part of the string).
- A UTF-8 byte order mark at the start of the file is kept.
- Key and block name lookups ignore ASCII case, like the engine.
- Blocks can be nested at most 64 levels deep (`MAX_DEPTH`). Maps use about seven.

Parse errors give a line, a column (in characters) and a reason, for example `line 120, column 5: a quoted text is never closed`.

## Encodings

A file that is valid UTF-8 is read as UTF-8. Any other file is read as Windows-1252, which is what Hammer writes on western Windows systems (accents, `ñ`, curly quotes). The Windows-1252 mapping covers all 256 byte values, so every file round-trips even if it was really written in another code page; only the displayed characters would be wrong in that case.

A document is written back in the encoding it was read with. Writing a character that Windows-1252 cannot store fails with `WriteError::Unencodable`; `Document::set_encoding` can switch to UTF-8.

## How lossless writing works

Every node can store the exact text around it: leading whitespace and comments, the text between key and value (or between a block name and `{`), the text before `}`, and whether each string was quoted.

Storing that for every node of a 40 MB map would be wasteful, so a node stores nothing when its formatting is exactly what Hammer writes:

- The first item of the file has nothing before it. Every other item starts on a new line indented with one tab per nesting level.
- Keys and values are quoted and separated by one space.
- Block names are unquoted (quoted only if they must be), followed by `{` alone on the next line at the same indentation, and `}` alone on its own line at the same indentation.
- Line endings are the document's line ending, detected as the most common one in the file (CRLF for Hammer files, CRLF for an empty file).
- The file ends with one line ending.

The writer regenerates exactly that text for nodes without stored formatting. Consequences:

- Unmodified files round-trip byte for byte, whatever their formatting.
- Changing a value keeps the node's formatting. If an unquoted value is changed to something that needs quotes (a space, a brace, empty text), it is quoted.
- New nodes are written in Hammer style, so edits look like Hammer saved them, and a node moved to another depth is re-indented correctly.
- `reset_format()` drops all stored formatting and rewrites a whole document or block in Hammer style.
- `content_eq()` compares documents, blocks and items ignoring formatting.

## Typed views

| Block                    | View                    | Access from `Document`                   |
| ------------------------ | ----------------------- | ---------------------------------------- |
| `versioninfo`            | `VersionInfo`           | `version_info()`                         |
| `visgroups` / `visgroup` | `Visgroup`              | `visgroups()`, `all_visgroups()`         |
| `viewsettings`           | `ViewSettings`          | `view_settings()`                        |
| `world`                  | `World`                 | `world()`                                |
| `solid`                  | `Solid`                 | `solids()`, `World::solids()`, `Entity::solids()` |
| `side`                   | `Side`                  | `Solid::sides()`                         |
| `dispinfo`               | `DispInfo`              | `Side::dispinfo()`                       |
| `group`                  | `Group`                 | `World::groups()`                        |
| `entity`                 | `Entity`                | `entities()`                             |
| `connections`            | `Connection`            | `Entity::connections()`                  |
| `editor`                 | `Editor`                | `editor()` on solids, entities, groups   |
| `cameras` / `camera`     | `Cameras`, `Camera`     | `cameras()`                              |
| `cordon` (old style)     | `Cordon`                | `cordon()`                               |
| `cordons` (new style)    | `CordonSet`, `Cordon`   | `cordons()`                              |

Notes:

- **Hidden objects.** Hammer stores objects hidden with "hide" inside `hidden` blocks (in the world for brushes, at the top level for entities). `solids()` and `entities()` include them, and `is_hidden()` tells them apart.
- **Field errors.** Fields that every object of its kind has return `Result<T, FieldError>`; optional fields return `Result<Option<T>, FieldError>`. `FieldError` is either `Missing` or `Invalid` and names the key and the bad value.
- **Planes.** `Side::plane_points()` returns the three points as written; `Side::plane()` builds a plane whose normal points out of the brush.
- **Connections.** A value such as `door,Open,,0,-1` is split on the ESC character (0x1B) when present, which newer games use, and on commas otherwise. With commas, the first two fields are target and input, the last two are delay and times to fire, and everything in between is the parameter, so parameters containing commas survive. Delay and times are kept as written; `delay_seconds()` and `times_to_fire()` parse them.
- **Editor visgroups.** An object can belong to several visgroups, one `visgroupid` key each; `Editor::visgroup_ids()` returns all of them.
- **Unknown data** (for example Hammer++ `vertices_plus` blocks) is not modeled but stays in the tree and is written back untouched.

## Ids

| Space      | Kinds                         |
| ---------- | ----------------------------- |
| `Object`   | world, solids, entities, groups |
| `Side`     | brush sides                   |
| `Visgroup` | visgroups                     |

Hammer numbers world, solids, entities and groups from one counter, so they must never share an id; sides and visgroups have counters of their own. `Document::id_summary()` gives the count and largest id per kind and `next_free(space)` for allocating new ids. `Document::id_problems()` reports missing, malformed and duplicate ids, hidden objects included.

## Brush geometry

`Solid::geometry()` (or `brush_from_planes()`) computes, from the side planes only:

- one polygon per side, in side order, counter-clockwise as seen from outside the brush (empty for a side that does not touch the brush),
- the distinct vertices,
- the axis-aligned bounding box.

Each polygon starts as a huge square on its plane and is clipped by every other plane, the way the map compilers do it. Points closer than `ON_EPSILON` (0.01 units) to a plane count as on it, and vertices on an axis-aligned plane get that plane's exact coordinate. Open brushes, brushes without volume and sides that cannot be read are errors. Displacement surfaces are not computed.

## Performance

Measured with `cargo bench -p gitvmf-vmf` on a generated map of about 40 MB (24000 brushes, 3000 entities), on a desktop PC:

| Operation                 | Time    |
| ------------------------- | ------- |
| Parse                     | ~210 ms |
| Write                     | ~55 ms  |
| Id summary                | ~9 ms   |
| Geometry of every brush   | ~100 ms |

## Limitations

- KeyValues escape sequences and conditionals such as `[$WIN32]` are not supported; VMF files do not use them.
- A value containing `"` cannot be written (`WriteError::QuoteInText`).
- Windows-1252 is assumed for files that are not UTF-8.

## Checking real maps

Real maps cannot be committed, but they can be checked locally. Point `GITVMF_REAL_MAPS` at a folder of `.vmf` files (searched recursively) and run the ignored test:

```sh
GITVMF_REAL_MAPS=/path/to/maps cargo test --release -p gitvmf-vmf --test real_maps -- --ignored --nocapture
```

On Windows PowerShell, set the variable with `$env:GITVMF_REAL_MAPS = "C:\path\to\maps"` first. The test fails if a map does not round-trip byte for byte and prints, per map, whether its layout is exactly Hammer style, id problems and brushes without geometry.
