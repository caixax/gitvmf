# Id references

Merges and visual diffs sometimes give objects new ids. Everything that refers to an id must follow, so the places that hold ids are listed here and kept in one table in the code (`crates/gitvmf-core/src/merge/refs.rs`).

| Id space | Renumbered when | Referred to by |
| -------- | --------------- | -------------- |
| Objects (world, solids, entities, groups) | Both sides of a merge add an object with the same id, or a conflict keeps their version | Editor `groupid` of the members of a Hammer group |
| Sides | Their solid is renumbered | `sides` of `info_overlay`, `sides` and `sides2` of `info_overlay_transition`, `sides` of `env_cubemap` (space separated side ids) |
| Visgroups | Both sides of a merge add a visgroup with the same id | Editor `visgroupid` of every member |

Entity outputs refer to entities by name (`targetname`), not by id, so renumbering never breaks them.

References are rewritten only inside the objects that come from the other side of the merge. A merged entity that keeps our side references is left as it is.
