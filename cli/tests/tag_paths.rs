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
        ("IF Missing >= 10 THEN B", "Missing"),
        ("IF AlarmBits < Ready[4] THEN B", "Ready[4]"),
        ("IF AlarmBits.0 THEN RESET AlarmBits.16", "AlarmBits.16"),
        ("IF AlarmBits.0 THEN AlarmBits[0]", "AlarmBits[0]"),
    ] {
        let parsed = parser::parse(lexer::lex(logic).unwrap()).unwrap();
        let error = semantic::validate_paths(&parsed, &program.tags).unwrap_err();
        assert!(error.contains(invalid_path), "{error}");
    }
}

#[test]
fn strict_validation_checks_contacts_and_all_output_targets() {
    let program = example();
    for (logic, invalid_path) in [
        ("IF AlarmBits THEN Running", "AlarmBits"),
        ("IF NOT AlarmBits THEN Running", "AlarmBits"),
        ("IF A AND [B OR AlarmBits] THEN Running", "AlarmBits"),
        ("IF Ready THEN Running", "Ready"),
        ("IF A THEN Ready", "Ready"),
        ("IF A THEN [B, SET AlarmBits]", "AlarmBits"),
        ("RESET Lines[0] IF A THEN B", "Lines[0]"),
        ("ENERGIZE AlarmBits", "AlarmBits"),
        ("IF A THEN B IF C THEN AlarmBits", "AlarmBits"),
    ] {
        let rung = parser::parse(lexer::lex(logic).unwrap()).unwrap();
        let error = semantic::validate_paths(&rung, &program.tags).unwrap_err();
        assert!(error.contains(invalid_path), "{logic} failed with {error}");
    }
}

#[test]
fn comparisons_use_the_selected_member_element_or_bit() {
    let program = example();
    let faults = "Lines[1].Stations[2].Motors[3].Faults";
    for logic in [
        format!("IF {faults}[0] > 0 THEN Running"),
        format!("IF {faults}[0].31 == Ready[1] THEN AlarmBits.0"),
        format!("IF {faults}[0] != AlarmBits THEN Ready[2]"),
    ] {
        let rung = parser::parse(lexer::lex(&logic).unwrap()).unwrap();
        semantic::validate_paths(&rung, &program.tags).unwrap();
    }

    for logic in [
        format!("IF {faults} == 0 THEN Running"),
        format!("IF {faults}[0] == TRUE THEN Running"),
        format!("IF {faults}[0].31 < 1 THEN Running"),
        "IF Lines[0] == Lines[1] THEN Running".into(),
        "IF Ready == TRUE THEN Running".into(),
    ] {
        let rung = parser::parse(lexer::lex(&logic).unwrap()).unwrap();
        assert!(
            semantic::validate_paths(&rung, &program.tags).is_err(),
            "{logic}"
        );
    }
}
