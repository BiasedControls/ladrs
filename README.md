# LADrs

## Purpose

This is a program / crate for compiling basic human readable logic to PLC programs. This program intends to be useful in the following ways:

- Generate PLC logic based on your own standards. For example, auto generate input/output mappings, faults, warnings, etc. from your own code generation apps.
- Generate UDTs, and tag lists from other tools. For example, from eplan you can create a file that this tool can interpret, and then convert into PLC tags you can import all at once.
- Use AI to generate ladder logic. At this point AI probably can generate the files itself. However this may be prone to error, heavy on token usage, and difficult for smaller models. With this tool, AI can generate human readable logic, and convert it.

## Language guide

The current language is a bit similar to structured text, with a few differences you will notice in these examples.

## Getting Started - File

_For more details, please read Grammar.md_

The file uses some toml aspects to identify what is what. For example, a simple program might look like this

```
[tags] # Tags
Tag1: BOOL
Tag2: REAL

[logic] # Logic section

[r1] # First rung
IF NOT Tag1 THEN Tag2

[r2] # Second rung
IF Tag2 THEN SET Tag3
```

### Notes

- If a tag is not defined (seen above in r2) the resolver can try to resolve it for you. Since SET is a bool command, the resolver can tell that this must be a bool tag.

  - You can turn this off by setting the tag resolver to strict, or None. It is None by default
  - This also works for UDTs, the resolver will try to dynamically add members as it parses so the UDT is constructed on the fly. Throws an error if a type can't be resolved. For example in EQU a member can be REAL or INT

- If a file only defines tags, the output is a format that imports only the tags, rather than tags and logic (i.e .csv rather than .L5X)

### Tags

Tag lists can be defined in a TOML style
