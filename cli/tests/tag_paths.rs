use ladrs::program::Program;
use ladrs::{lexer, parser, semantic};

fn example() -> Program {
    toml::from_str(include_str!("../../examples/tag_paths.toml")).unwrap()
}

#[test]
fn resolve_paths_from_toml_and_rungs() {
    let program = example();
    for rung in &program.rungs {
        let parsed = parser::parse(lexer::lex(&rung.logic).unwrap()).unwrap();
        semantic::validate_paths(&parsed, &program.tags).unwrap();
    }

    let path = "Lines[1].Stations[2].Motors[3].Faults[0].15";
    let bit = program.tags.resolve_tag(path).unwrap();
    assert_eq!(bit.definition.name, "Faults");
    assert_eq!(bit.definition.data_type, "DINT");
    assert_eq!(bit.data_type, "BOOL");
    assert_eq!(bit.array_length, None);
}

#[test]
fn check_paths_in_nested_expressions_and_action_targets() {
    let program = example();
    for (logic, invalid_path) in [
        (
            "IF AlarmBits.0 OR NOT EQU(1, ABS(Lines[3])) THEN AlarmBits.1",
            "Lines[3]",
        ),
        (
            "IF AlarmBits.0 OR [AlarmBits.1 OR AlarmBits.16] THEN AlarmBits.2",
            "AlarmBits.16",
        ),
        (
            "IF AlarmBits.0 AND AlarmBits.1 AND AlarmBits.16 THEN AlarmBits.2",
            "AlarmBits.16",
        ),
        ("SET AlarmBits.16 IF A THEN B", "AlarmBits.16"),
        ("IF A THEN [B, [RESET Missing, D]]", "Missing"),
        ("IF A THEN FB_CALL(B, Read(Ready[4]))", "Ready[4]"),
        ("IF AlarmBits.0 THEN RESET AlarmBits.16", "AlarmBits.16"),
        ("IF AlarmBits.0 THEN AlarmBits[0]", "AlarmBits[0]"),
    ] {
        let parsed = parser::parse(lexer::lex(logic).unwrap()).unwrap();
        let error = semantic::validate_paths(&parsed, &program.tags).unwrap_err();
        assert!(error.contains(invalid_path), "{error}");
    }
}
