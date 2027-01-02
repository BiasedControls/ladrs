# LADrs

## Purpose

This is a program / crate for compiling basic human readable logic to PLC programs. This program intends to be useful in the following ways:

- Generate PLC logic based on your own standards. For example, auto generate input/output mappings, faults, warnings, etc. from your own code generation apps.
- Generate UDTs, and tag lists from other tools. For example, from eplan you can create a file that this tool can interpret, and then convert into PLC tags you can import all at once.
- Use AI to generate ladder logic. At this point AI probably can generate the files itself. However this may be prone to error, heavy on token usage, and difficult for smaller models. With this tool, AI can generate human readable logic, and convert it.

## Tags and user-defined types

Define each user-defined type (UDT) once in `[[tags.udt]]` with a `name` and `members`. Use that name as the `type` of any global tag, local tag or member. Here both motors share the same definition.

```toml
name = "Demo"
version = "36.00"

[tags]
global = [
    { name = "MotorA", type = "Motor_UDT" },
    { name = "MotorB", type = "Motor_UDT" },
]
local = [{ name = "BothRunning", type = "BOOL" }]

[[tags.udt]]
name = "Motor_UDT"
members = [{ name = "Running", type = "BOOL" }]

[[rungs]]
logic = "IF MotorA.Running AND MotorB.Running THEN BothRunning"
```

Add `length` to a tag or member to make it a zero-based array. See [examples/tag_paths.toml](examples/tag_paths.toml) for nested UDTs and arrays.

To reuse definitions across files, move them to `shared.toml` and pass `--tags shared.toml`. This merges both tags and UDTs. Strict mode checks references and types. The default mode allows references to tags already present in the destination.

## Export an Allen-Bradley routine

From the workspace root, generate the [motor example](examples/allen_bradley.toml) with tag checks enabled.

```sh
cargo run -p ladrs -- --path examples/allen_bradley.toml --plc ab --tag-resolver strict --out target
```

This writes `target/Motor_Control.L5X`. You can also supply a specific `.L5X` filename. Omit `--out` to print the parsed rungs without generating a file.

Each file describes one routine. The name becomes the routine name and the version selects the Logix software revision. For example, `36.0.1` becomes `36.00`.

The generator writes global tags under `MainController` and local tags under `MainProgram`. It writes each UDT once, before any type that uses it. Initial values are zero or empty strings. BOOL arrays are rounded up to groups of 32 in the export while strict validation uses the declared length.

Calls with tag or literal arguments pass through as instructions. The destination project must supply any custom instruction definitions. Nested calls, expressions inside arguments and negated calls are unsupported. Verify the routine in an offline Studio 5000 project before use.

## Export a Siemens block

Generate the [motor data block](examples/siemens_db.toml) and choose either an FC or an FB for the [motor logic](examples/siemens.toml). Each command writes one TIA Portal Openness XML file.

```sh
cargo run -p ladrs -- --plc siemens --block db --path examples/siemens_db.toml --out out
cargo run -p ladrs -- --plc siemens --block fc --path examples/siemens.toml --tag-resolver strict --out out
cargo run -p ladrs -- --plc siemens --block fb --path examples/siemens.toml --tag-resolver strict --out out
```

| Block | File in `out/` | How tags are stored |
| --- | --- | --- |
| `fc` (default) | `FC_MotorControl.xml` | Local tags are temporary. Assign them before reading them on each call. |
| `fb` | `FB_MotorControl.xml` | Local tags are static and keep their values between calls in the same instance. |
| `db` | `DB_MotorData.xml` | Both tag lists become static members of a global DB. Rungs are optional and ignored. |

The TOML `name` is the block name inside TIA. Use a directory or an explicit `.xml` filename for `--out`. The exporter requests automatic block numbering and uses the V18 XML format by default, including for the [ladder tour](examples/ladder_tour.toml). Set `version = "16"` for the V16 format.

In an FC or FB, globals refer to existing PLC tags or DBs. In [the motor logic](examples/siemens.toml), the global tag `MotorData` uses `Motor_UDT` so strict mode can check paths like `MotorData.Running`. For DB fields and local tags, the exporter expands UDTs into nested `Struct` fields.

Each rung becomes one LAD network. The exporter supports contacts, negation, series and parallel paths, comparisons, coils, `SET`, `RESET` and `MOVE(source, destination)`. A standalone `NOP()` produces a blank network. Custom block calls and instance DB generation are outside this first version.

For the example, import `DB_MotorData.xml` first, then **one** of the two `MotorControl` blocks. Create an instance when calling the FB. Compile and review the result in an offline TIA project before use.

From Rust, use `ladrs::generators::siemens` with an existing `Program`.

```rust
use ladrs::generators::siemens::{Block, generate_block};

let xml = generate_block(&program, Block::Fb, true)?;
```

## Allen-Bradley export benchmarks

Each run started a fresh release CLI process with `--plc ab --tag-resolver strict` and wrote one new L5X file. Wall time includes startup, reading the TOML, parsing and validating the rungs, generating tags, UDTs and ladder logic, and writing the file through process exit.

| Program | Rungs | Median (s) | Min–max (s) | L5X size | Timed runs |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Motor control](examples/allen_bradley.toml) | 3 | 0.00226 | 0.00153–0.00459 | 3.69 KiB | 101 |
| [Ladder tour](examples/ladder_tour.toml) | 17 | 0.00239 | 0.00173–0.00336 | 11.32 KiB | 101 |
| Repeated ladder tour | 100,000 | 1.351 | 1.302–1.433 | 19.89 MiB | 11 |

The large program repeated the 17 rungs and their comments in order, keeping one set of tag and UDT declarations. The median time corresponds to about **74,000 rungs per second**. After timing, we verified that all 100,000 rungs were numbered sequentially and that their comments and instructions matched the repeating sequence.

Measured on Linux x86-64 with an Intel Core i5-9300H, an ext4 filesystem on NVMe and Rust 1.99.0. Each input had one warm-up run. Compilation, input preparation and XML verification were outside the timer. The CLI used normal buffered file writes without forcing a disk sync.
