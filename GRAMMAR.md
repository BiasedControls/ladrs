# LADrs syntax

Use one TOML file per routine or block. Put its `name` and the target software `version` first. Both are required strings. Tags and rungs are optional.

```toml
name = "StationCheck"
version = "36.00"

[tags]
global = [{ name = "Stations", type = "Station_UDT", length = 2 }]
local = [
    { name = "Ready", type = "BOOL" },
    { name = "Speed", type = "REAL" },
    { name = "Mode", type = "STRING" },
    { name = "LastCode", type = "INT" },
]

# Alternatively, replace the [tags] block above with one table per tag.
# [[tags.global]]
# name = "Stations"
# type = "Station_UDT"
# length = 2

# [[tags.local]]
# name = "Ready"
# type = "BOOL"

# [[tags.local]]
# name = "Speed"
# type = "REAL"

# [[tags.local]]
# name = "Mode"
# type = "STRING"

# [[tags.local]]
# name = "LastCode"
# type = "INT"

[[tags.udt]]
name = "Station_UDT"
members = [
    { name = "Online", type = "BOOL" },
    { name = "Faults", type = "DINT" },
]

[[rungs]]
comment = "Check the first station"
logic = "IF Stations[0].Online AND Stations[0].Faults == 0 THEN Ready"
```

## Template variables

Define string variables in an optional `[variables]` table. This just works as a find and replace, so that you can use your toml files as templates.

```toml
name = "{{motor_name}}_Control"
version = "36.00"

[variables]
motor_name = "Motor_1"

[tags]
global = [
    { name = "{{motor_name}}_Running", type = "BOOL" },
    { name = "{{motor_name}}_Indicator", type = "BOOL" },
]

[[rungs]]
comment = "Show when {{motor_name}} is running"
logic = "IF {{motor_name}}_Running THEN {{motor_name}}_Indicator"
```

Variable names are case-sensitive. Spaces inside the braces are optional. An undefined variable or missing `}}` is an error. TOML keys and numeric fields such as `length` stay unchanged.

A file passed with `--tags` inherits the program's variables. Its own `[variables]` entries override matching names only in that file.

See the [motor latch example](examples/mtr_latch_with_debug_and_tags.toml) for a complete program using a UDT.

## Tags and types

- List tags under `[tags]` as above, or use one `[[tags.global]]` or `[[tags.local]]` table per tag.
- Give each tag or member a `name`, a `type` and an optional `comment`. Common types include `BOOL`, `INT`, `DINT`, `REAL` and `STRING`.
- Use letters, digits and underscores in names. Avoid reserved words like `Reset`, `TRUE` and `FALSE`.
- Define each user-defined type (UDT) once in `[[tags.udt]]`. Reuse its name as the `type` of any tag or member.
- Set `length` to a positive integer for an array. Even `length = 1` requires an index.

Array indexes and bit numbers start at zero. `Stations[1].Faults.3` selects bit 3 of the second station's `Faults` member. See [nested arrays and tag paths](examples/tag_paths.toml).

## Rungs

Repeat `[[rungs]]` in scan order. Each rung needs a `logic` string. Use `comment` for an exported description or `#` outside strings for notes in the TOML file.

Write `IF condition THEN action` or just an action. Every path must end in an action. Keywords and tag references are case-insensitive.

### Conditions

- Use a `BOOL` tag or bit as a contact. `NOT` inverts a condition, `AND` connects contacts in series and `OR` connects them in parallel.
- Numbers support `==`, `!=`, `<`, `<=`, `>` and `>=`. Booleans and strings support `==` and `!=`. For example, `Speed >= -0.5`, `Ready == TRUE` or `Mode != 'Auto'`.
- Comparisons come first, then `NOT`, `AND` and `OR`.

### Parentheses and brackets

`OR` needs no parentheses. `IF A OR B THEN X` puts A and B in parallel.

**Parentheses `()`** group conditions. Since `AND` takes precedence over `OR`, grouping changes where C sits on the rung.

- `IF A OR B AND C THEN X` puts C in series with B only.
- `IF (A OR B) AND C THEN X` puts C in series after the parallel branches rejoin.

**Square brackets `[]`** group ladder branches. `[A OR B]` and `(A OR B)` give the same result. Brackets also allow comma-separated paths with their own actions, as in `IF [A THEN X, B THEN Y]`.

### Actions and branches

The examples use `BOOL` tags and Allen-Bradley instruction names.

| Logic                     | What it does                                            |
| ------------------------- | ------------------------------------------------------- |
| `X` or `ENERGIZE X`       | An unconditional `OTE(X)`                               |
| `IF A THEN X`             | `XIC(A)` followed by `OTE(X)`                           |
| `IF NOT A THEN X`         | `XIO(A)` followed by `OTE(X)`                           |
| `IF A THEN SET X`         | `XIC(A)` followed by `OTL(X)`                           |
| `IF B THEN RESET X`       | `XIC(B)` followed by `OTU(X)`                           |
| `IF [A OR B] THEN X`      | Parallel `XIC(A)` and `XIC(B)` feeding `OTE(X)`         |
| `IF A THEN [X, SET Y]`    | `XIC(A)` feeding parallel outputs `OTE(X)` and `OTL(Y)` |
| `IF [A THEN X, B THEN Y]` | `XIC(A) OTE(X)` in parallel with `XIC(B) OTE(Y)`        |
| `IF A THEN X IF B THEN Y` | `XIC(A)`, `OTE(X)`, `XIC(B)` and `OTE(Y)` in series     |

### Nested branches

```toml
[[rungs]]
logic = "IF Ready AND [A OR B AND [C OR D]] THEN X"
```

```text
|   Ready       A                      X    |
|----| |----+--| |----------------+---( )---|
|           |   B       C         |         |
|           +--| |--+--| |--+-----+         |
|                   |   D   |               |
|                   +--| |--+               |
```

`Ready` is common to both paths. The upper path goes through `A`. The lower path splits again after `B`, so either `C` or `D` completes it. Both paths rejoin before coil `X`.

### Instruction calls

Calls can be conditions or actions, as in `IF EQU(Faults, 0) THEN MOVE(Code, LastCode)`. Keep the parentheses for calls without arguments, such as `NOP()`. For export, pass tags or literals and check the [Allen-Bradley](README.md#export-an-allen-bradley-routine) or [Siemens](README.md#export-a-siemens-block) limits.

## Check a file

Run this from the repository root with the [ladder tour](examples/ladder_tour.toml) or your own file.

```sh
cargo run -q -p ladrs -- --path examples/ladder_tour.toml --tag-resolver strict
```

This prints the parsed rungs and checks tag paths, bounds and types without exporting. Add `--tags shared.toml` for shared tags and UDTs.

- **Duplicate key** — Pick one style per scope. Mixing `local = [...]` and `[[tags.local]]` defines the same list twice.
- **Rung parse error** — Count `[[rungs]]` from 1. Check for a missing `THEN`, unmatched brackets or `=` where you meant `==`.
- **Unknown tag or member** — Check each part of the path against its declaration and the UDT's `members`.
- **Requires BOOL** — Select a bit such as `Faults.0` or use a comparison such as `Faults != 0`.
