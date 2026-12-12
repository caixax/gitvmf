# Diff JSON format

`gitvmf diff --json` and the `changes` part of `gitvmf show --json` print the differences between two versions of a project in this format. The `format` field is the version of the format; it changes only when existing fields change meaning or disappear. New fields may be added at any time, so readers should ignore fields they do not know.

## Top level

```json
{
  "format": 1,
  "from": "3a53677",
  "to": null,
  "files": [ ... ]
}
```

| Field    | Type           | Meaning |
| -------- | -------------- | ------- |
| `format` | number         | Version of this format, currently `1`. |
| `from`   | text or `null` | Short id of the older version; `null` before the first save. |
| `to`     | text or `null` | Short id of the newer version; `null` for the files on disk. |
| `files`  | list           | Changed files, sorted by path. Empty when nothing differs. |

## Files

```json
{
  "path": "mapsrc/cave.vmf",
  "kind": "modified",
  "category": "map",
  "map": { ... }
}
```

| Field      | Type   | Meaning |
| ---------- | ------ | ------- |
| `path`     | text   | Path relative to the project folder, with `/`. |
| `kind`     | text   | `added`, `modified`, `deleted`, `renamed` or `conflicted`. |
| `category` | text   | `map`, `asset`, `project` or `other`. |
| `from`     | text   | Only for `renamed`: the previous path. |
| `map`      | object | Only for changed or renamed maps: the object by object differences (see below). |
| `counts`   | object | Only for added or deleted maps: `{ "solids": 12, "entities": 3 }`. |
| `error`    | text   | Only when a map could not be read: why. |

## Map differences

```json
{
  "world": [ { "key": "skyname", "old": "sky_day01_01", "new": "sky_night" } ],
  "objects": [ ... ],
  "visgroups": [ ... ],
  "other": [ "versioninfo" ]
}
```

| Field       | Meaning |
| ----------- | ------- |
| `world`     | Changed worldspawn keyvalues (map settings). Each has `key`, `old` and `new`; `old` is `null` for a new key and `new` is `null` for a removed one. |
| `objects`   | Added, removed and changed solids, entities and groups, see below. |
| `visgroups` | Added, removed and changed visgroups, see below. |
| `other`     | Names of other top level blocks that changed, such as `versioninfo` or `cordons` (when cordons are saved). |

Editor state is never reported: cameras, grid settings, the save counter, which visgroups are shown, and cordons unless the project saves them.

### Objects

```json
{
  "kind": "entity",
  "id": 6,
  "change": "modified",
  "classname": "func_door",
  "targetname": "door_main",
  "bounds": { "min": [-64, 248, 0], "max": [64, 264, 128] },
  "details": [
    { "type": "key_value", "key": "speed", "old": "100", "new": "150" }
  ]
}
```

| Field        | Type   | Meaning |
| ------------ | ------ | ------- |
| `kind`       | text   | `solid`, `entity` or `group`. |
| `id`         | number | The object id. Objects are matched by id between versions. |
| `change`     | text   | `added`, `removed` or `modified`. |
| `classname`  | text   | Entities only. |
| `targetname` | text   | Entities with a name only. |
| `entity`     | number | Solids of a brush entity only: the id of the entity. Such solids follow their entity in the list. |
| `bounds`     | object | Solids and brush entities: `min` and `max` corners. For removed objects, where they were. |
| `origin`     | list   | Point entities: `[x, y, z]`. For removed entities, where they were. |
| `details`    | list   | Changed objects only: how they changed, see below. A brush entity with an empty list changed only in its solids. |

### Details

Each detail has a `type` and fields depending on it. Side ids are the ids in the newer version.

| `type`               | Fields | Meaning |
| -------------------- | ------ | ------- |
| `moved`              | `offset: [x, y, z]` | The object moved without changing shape. For a brush entity that moved as a whole this is reported once, on the entity. |
| `reshaped`           | `old`, `new` bounds (each may be missing) | The shape of a solid changed. |
| `material`           | `sides`, `old`, `new` | Sides got another material. Case changes are not reported. |
| `texture_alignment`  | `sides` | Texture axes, scale, rotation, lightmap scale or smoothing changed. Shifts that only follow a move (texture lock) are not reported. |
| `displacement`       | `sides` | Displacement data changed. |
| `key_value`          | `key`, `old`, `new` | An entity keyvalue changed; `old` or `new` is `null` when the key was added or removed. Repeated keys are joined with `, `. |
| `connection_added`   | `connection` | An output was added. |
| `connection_removed` | `connection` | An output was removed. |
| `visgroups`          | `added`, `removed` | Visgroup membership changed; each item has `id` and, when known, `name`. |
| `group`              | `old`, `new` | Hammer group membership changed (group ids or `null`). |
| `color`              | `old`, `new` | The editor color changed. |
| `comments`           | `old`, `new` | The editor comments changed. |
| `hidden`             | `hidden` | The object was hidden (`true`) or shown again (`false`) with Hammer's hide command. |
| `other`              | `what` | Something else changed, described in words. |

A connection has the fields `output`, `target`, `input`, `parameter`, `delay` and `times` as text, as written in the map (`times` is `-1` for unlimited).

Sides are matched by id first and then by plane, so sides that Hammer renumbers after vertex editing or clipping are not reported.

### Visgroups

```json
{ "id": 2, "change": "modified", "name": "Door frames", "details": [ { "key": "name", "old": "Doors", "new": "Door frames" } ] }
```

`details` lists changes of `name`, `color` and `parent` (the parent visgroup id) for changed visgroups. For removed visgroups `name` is the old name.
