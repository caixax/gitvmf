# Merging maps

When two lines of work on a map come together (`gitvmf merge <branch>`, or any git merge in a gitvmf project), gitvmf merges the map object by object instead of line by line. It compares three versions: the common starting point (base), the current branch (ours) and the branch being merged (theirs). Editor state is removed first, so cameras and grid settings never conflict.

## Rules

| Situation | Result |
| --------- | ------ |
| An object changed on one side only | That change is taken. |
| An object changed the same way on both sides | Kept once. |
| An object added on both sides with the same id | Both are kept; theirs gets a free id (and so do its sides), and references to the old ids are rewritten. |
| An entity changed on both sides, in different keyvalues, outputs or brushes | Merged: each side's changes are kept. |
| An object changed differently on both sides | Conflict: both versions are kept. |
| An object changed on one side and deleted on the other | Conflict: the changed version is kept. |
| A map setting (worldspawn keyvalue) set differently on both sides | Conflict: ours is kept and the conflict is reported. |
| Visgroups added on both sides with the same id | Both are kept; theirs gets a free id and their objects follow. |

Objects are world brushes, entities (with their brushes), Hammer groups and visgroups. Other top level blocks (for example saved cordons) are merged as a whole.

## Conflicts

A conflict never puts text markers in the map. Both versions of the object stay in the map: ours in the visgroup `gitvmf_conflict_ours`, theirs (with new ids) in `gitvmf_conflict_theirs`. Open the map in Hammer, compare them by toggling the two visgroups, delete the version you do not want and take the other out of the conflict visgroup, then run `gitvmf save` to finish the merge. `gitvmf merge --abort` gives up and puts the files back. While a merge is open, `gitvmf status` says so.

The merged map is always a valid map with unique ids. The ids that may change and the places that refer to them are listed in [id-references.md](id-references.md).
