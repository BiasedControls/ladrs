---
name: ladrs
description: Turn PLC behavior or tag specifications into ladder logic with LADrs. Use for authoring or editing LADrs TOML, exporting Allen-Bradley Studio 5000 L5X routines, or generating Siemens TIA Portal FC, FB and global DB XML.
---

# Generate ladder logic with LADrs

Read [GRAMMAR.md](GRAMMAR.md) before writing or editing LADrs TOML. See [the ladder tour](examples/ladder_tour.toml) for a complete program.

Choose the target revision and tag scopes. Check how outputs behave when conditions go false and which values must persist between scans. Keep the TOML as the editable source and regenerate the XML after changes.

## Export and check

1. Run commands from the directory containing this skill. [Check the source](GRAMMAR.md#check-a-file) with `--tag-resolver strict`. Omit strict mode only when relying on undeclared project symbols.
2. Follow the [Allen-Bradley](README.md#export-an-allen-bradley-routine) or [Siemens](README.md#export-a-siemens-block) export instructions. Use the requested source path, target and output file.
3. Parse the exported XML and check the block name, scopes, rung order, comments and instructions against the request. Fix errors in the source. Report which checks ran and whether the file was imported and compiled in the vendor software.
