# LADrs

## Purpose

This is a program / crate for compiling basic human readable logic to PLC programs. This program intends to be useful in the following ways:

- Generate PLC logic based on your own standards. For example, auto generate input/output mappings, faults, warnings, etc. from your own code generation apps.
- Generate UDTs, and tag lists from other tools. For example, from eplan you can create a file that this tool can interpret, and then convert into PLC tags you can import all at once.
- Use AI to generate ladder logic. At this point AI probably can generate the files itself. However this may be prone to error, heavy on token usage, and difficult for smaller models. With this tool, AI can generate human readable logic, and convert it.

## Export an Allen-Bradley routine

From the workspace root, generate the [motor example](examples/allen_bradley.toml) with tag checks enabled.

```sh
cargo run -p ladrs -- --path examples/allen_bradley.toml --plc ab --tag-resolver strict --out target
```

This writes `target/Motor_Control.L5X`. You can also supply a specific `.L5X` filename. Omit `--out` to print the parsed rungs without generating a file.

Each file describes one routine. The name becomes the routine name and the version selects the Logix software revision. For example, `36.0.1` becomes `36.00`.

```toml
name = "Demo"
version = "36.00"

[tags]
global = [{ name = "Start", type = "BOOL" }]
local = [{ name = "Running", type = "BOOL" }]

[[rungs]]
logic = "IF Start THEN Running"
```

The generator writes global tags under `MainController` and local tags under `MainProgram`. Use `--tags other.toml` to merge another `[tags]` section. Strict mode checks references and types. The default mode allows references to tags already present in the destination.

Define a UDT inline with `members` on each instance. The exporter emits each matching definition once. Initial values are zero or empty strings. BOOL arrays are rounded up to groups of 32 in the export while strict validation uses the declared length.

Calls with tag or literal arguments pass through as instructions. The destination project must supply any custom instruction definitions. Nested calls, expressions inside arguments and negated calls are unsupported. Verify the routine in an offline Studio 5000 project before use.
