---
name: ladrs
description: Turn PLC behavior or tag specifications into ladder logic with LADrs. Use for authoring or editing LADrs TOML, exporting Allen-Bradley Studio 5000 L5X routines, or generating Siemens TIA Portal FC, FB and global DB XML.
---

# Generate ladder logic with LADrs

Write one TOML file per routine or block. Keep it as the editable source and regenerate the XML after changes. Run commands from the directory containing this skill.

## Author the logic

Choose the target revision, list inputs and outputs by scope, and put rungs in scan order. Check how signals behave when false and which state must persist between scans. Use this complete example as a starting point.

```toml
name = "Inspection"
version = "36.00"

[tags]
global = [{ name = "Part", type = "Part_UDT" }]
local = [{ name = "Pass", type = "BOOL" }]

[[tags.udt]]
name = "Part_UDT"
members = [
    { name = "Present", type = "BOOL" },
    { name = "Weight", type = "REAL" },
]

[[rungs]]
comment = "Accept a present part within the weight limits"
logic = "IF Part.Present AND Part.Weight >= 99.5 AND Part.Weight <= 100.5 THEN Pass"
```

- Define each user-defined type (UDT) once in `[[tags.udt]]`. Put `members` on the definition and reuse its name as the `type` of local tags, global tags or other UDT members.
- Add `length` to a tag or member for a zero-based array. In `Stations[0].Readers[1].Faults[0].15`, the final `.15` selects bit 15. See [the ladder tour](examples/ladder_tour.toml) for nested UDTs and rung patterns.
- Use BOOL contacts, `NOT`, `AND` (series), `OR` (parallel), and parentheses for grouping. Comparisons use `==`, `!=`, `<`, `<=`, `>`, `>=`. Use single quotes around string literals inside TOML double quotes.
- `IF A THEN B` energizes B while A is true and clears it otherwise. A bare `B` is unconditional. Use `SET B` to latch and `RESET B` to unlatch. If both can fire, scan order determines the final value.
- Use `IF [A OR B] AND NOT C THEN [X, SET Y]` for shared conditions and parallel outputs. Use `IF [A THEN X, B THEN Y]` for independent paths. Every complete path needs an action.

## Export and check

Save the example as `Inspection.toml`. Substitute the actual paths and target when generating a different program.

```sh
cargo run -q -p ladrs -- --plc ab --path Inspection.toml --tag-resolver strict --out out/Inspection.L5X
```

Use `--tags shared.toml` to merge tags and UDTs from another file. Strict mode checks declared paths, bounds and types. Omit strict mode only when relying on undeclared project symbols. Omitting `--out` prints the parsed rungs.

**Allen-Bradley** uses `global` for controller tags and `local` for program tags. Use Logix identifiers and the destination software revision. Calls accept tags or literals. Custom instructions must already exist in the destination. See [the motor example](examples/allen_bradley.toml).

**Siemens** uses `--plc siemens --block fc`, `fb` or `db` and an `.xml` output. Use version `"18"` or `"16"`. FC locals are temporary and FB locals are static. Globals reference existing tags or DB paths. A global DB exports both tag lists as static data and ignores rungs. See [the example DB](examples/siemens_db.toml) and [matching logic](examples/siemens.toml). Custom calls and instance DB generation are unsupported.

Parse the exported XML and check the block name, scopes, rung order, comments and instructions against the request. Fix errors in the source. Report which checks ran and whether the file was imported and compiled in the vendor software.
