use ladrs::generators::allen_bradley::generate_routine;
use ladrs::program::Program;
use ladrs::tag::UserDefinedType;
use roxmltree::Document;
use std::{fs, process::Command};

fn motor() -> Program {
    toml::from_str(include_str!("../../examples/allen_bradley.toml")).unwrap()
}

#[test]
fn routine_includes_both_scopes_and_packed_boolean_members() {
    let xml = generate_routine(&motor(), true).unwrap();
    let doc = Document::parse(&xml).unwrap();
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "RSLogix5000Content");
    assert_eq!(root.attribute("TargetName"), Some("Motor_Control"));
    assert_eq!(root.attribute("TargetType"), Some("Routine"));
    assert_eq!(root.attribute("SoftwareRevision"), Some("36.00"));

    let find = |kind, name| {
        root.descendants()
            .find(|n| n.has_tag_name(kind) && n.attribute("Name") == Some(name))
            .unwrap()
    };
    let routine = find("Routine", "Motor_Control");
    assert_eq!(routine.attribute("Use"), Some("Target"));
    assert_eq!(routine.attribute("Type"), Some("RLL"));
    for (name, scope) in [("Motor", "Controller"), ("Debug", "Program")] {
        let tag = find("Tag", name);
        assert!(tag.parent().unwrap().parent().unwrap().has_tag_name(scope));
    }
    let running = find("Member", "Running");
    let faulted = find("Member", "Faulted");
    assert_eq!(running.attribute("DataType"), Some("BIT"));
    let host = find("Member", running.attribute("Target").unwrap());
    assert_eq!(host.attribute("Hidden"), Some("true"));
    assert_eq!(host.attribute("DataType"), Some("SINT"));
    assert_eq!(running.attribute("Target"), faulted.attribute("Target"));
    assert_eq!(running.attribute("BitNumber"), Some("0"));
    assert_eq!(faulted.attribute("BitNumber"), Some("1"));
    assert_eq!(
        find("Member", "FaultCodes").attribute("Dimension"),
        Some("2")
    );
    assert_eq!(
        find("DataValueMember", "Running").attribute("DataType"),
        Some("BOOL")
    );
    let rungs: Vec<_> = routine
        .descendants()
        .filter(|n| n.has_tag_name("Rung"))
        .collect();
    assert_eq!(rungs.len(), 3);
    assert_eq!(rungs[0].attribute("Number"), Some("0"));
    assert_eq!(rungs[2].attribute("Number"), Some("2"));
    let text = rungs[1]
        .children()
        .find(|n| n.has_tag_name("Text"))
        .unwrap();
    assert_eq!(
        text.text(),
        Some("[NE(Motor.FaultCodes[0],0)OTL(Alarms.0),GE(Motor.Speed,100.5)OTL(Alarms.1)];")
    );
}

#[test]
fn emits_nested_types_once_in_dependency_order_and_escapes_comments() {
    let mut program: Program =
        toml::from_str(include_str!("../../examples/tag_paths.toml")).unwrap();
    program.rungs.truncate(1);
    let mut second = program.tags.global[0].clone();
    second.name = "Spare".into();
    second.data_type = "line_udt".into();
    second.length = None;
    program.tags.local.push(second);
    program.rungs[0].comment = "check < & ]]> end".into();

    let xml = generate_routine(&program, true).unwrap();
    let doc = Document::parse(&xml).unwrap();
    let types: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("DataType"))
        .map(|n| n.attribute("Name").unwrap())
        .collect();
    assert_eq!(types, ["Motor_UDT", "Station_UDT", "Line_UDT"]);
    for (name, count) in [("Lines", 3), ("Spare", 1)] {
        let tag = doc
            .descendants()
            .find(|n| n.has_tag_name("Tag") && n.attribute("Name") == Some(name))
            .unwrap();
        assert_eq!(tag.attribute("DataType"), Some("Line_UDT"));
        let motors = tag.descendants().filter(|n| {
            n.has_tag_name("Structure") && n.attribute("DataType") == Some("Motor_UDT")
        });
        assert_eq!(motors.count(), count * 5 * 10);
    }
    let text = doc.descendants().find(|n| n.has_tag_name("Text")).unwrap();
    assert_eq!(
        text.text(),
        Some("XIC(Lines[1].Stations[2].Motors[3].Faults[0].15)OTL(AlarmBits.0);")
    );
    let comment = doc
        .descendants()
        .find(|n| n.has_tag_name("Comment"))
        .unwrap();
    assert_eq!(comment.text(), Some("check < & ]]> end"));
    let array = doc
        .descendants()
        .find(|n| n.has_tag_name("Array") && n.attribute("DataType") == Some("Line_UDT"))
        .unwrap();
    assert_eq!(array.attribute("Dimensions"), Some("3"));
    assert_eq!(
        array
            .children()
            .filter(|n| n.has_tag_name("Element"))
            .count(),
        3
    );
}

#[test]
fn starts_a_new_byte_after_eight_bools_or_a_non_bool() {
    let mut program = motor();
    let mut members = program.tags.udts[0].members().clone();
    let mut flag = members[0].clone();
    for i in 2..9 {
        flag.name = format!("Flag{i}");
        members.insert(i, flag.clone());
    }
    flag.name = "LastFlag".into();
    members.push(flag);
    program.tags.udts[0] = UserDefinedType::new("Motor_UDT".into(), members);

    let xml = generate_routine(&program, true).unwrap();
    let doc = Document::parse(&xml).unwrap();
    let bits: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("Member") && n.attribute("DataType") == Some("BIT"))
        .collect();
    assert_eq!(bits[7].attribute("BitNumber"), Some("7"));
    assert_eq!(bits[8].attribute("BitNumber"), Some("0"));
    assert_ne!(bits[7].attribute("Target"), bits[8].attribute("Target"));
    assert_eq!(bits[9].attribute("BitNumber"), Some("0"));
    assert_ne!(bits[8].attribute("Target"), bits[9].attribute("Target"));
}

#[test]
fn bool_equality_uses_contacts_and_array_padding_does_not_change_source_bounds() {
    let mut program = motor();
    program.tags.local[0].length = Some(4);
    program.rungs.truncate(1);
    program.rungs[0].logic = "IF Debug[3] == Start_PB THEN Motor.Running".into();
    let xml = generate_routine(&program, true).unwrap();
    assert!(
        xml.contains("[XIC(Debug[3])XIC(Start_PB),XIO(Debug[3])XIO(Start_PB)]OTE(Motor.Running);")
    );
    let doc = Document::parse(&xml).unwrap();
    let array = doc.descendants().find(|n| n.has_tag_name("Array")).unwrap();
    assert_eq!(array.attribute("Dimensions"), Some("32"));
    program.rungs[0].logic = "IF Debug[4] THEN Motor.Running".into();
    assert!(
        generate_routine(&program, true)
            .unwrap_err()
            .contains("out of bounds")
    );
}

#[test]
fn rejects_duplicate_udts_and_reports_the_failing_rung() {
    let mut program = motor();
    program.tags.udts.push(program.tags.udts[0].clone());
    assert!(
        generate_routine(&program, true)
            .unwrap_err()
            .contains("Duplicate UDT")
    );
    program.tags.udts.pop();
    program.rungs[1].logic = "IF Missing THEN Debug".into();
    let error = generate_routine(&program, true).unwrap_err();
    assert!(error.contains("rung 2") && error.contains("Missing"));
    program.rungs[1].logic = "MotorFB(Debug AND Motor.Running)".into();
    let error = generate_routine(&program, true).unwrap_err();
    assert!(error.contains("rung 2") && error.contains("MotorFB"));
}

#[test]
fn cli_expands_motor_variables_in_the_routine_and_shared_tags() {
    let dir = std::env::temp_dir().join(format!("ladrs-variables-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let tags = dir.join("tags.toml");
    fs::write(
        &tags,
        r#"
        [variables]
        suffix = "Permit"
        [tags]
        local = [{ name = "{{motor_name}}_{{suffix}}", type = "BOOL" }]
        "#,
    )
    .unwrap();

    let result = Command::new(env!("CARGO_BIN_EXE_ladrs"))
        .args(["--path", "../examples/mtr_latch_with_debug_and_tags.toml"])
        .arg("--tags")
        .arg(tags)
        .args(["--tag-resolver", "strict", "--out"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let xml = fs::read_to_string(dir.join("MotorTest.L5X")).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(xml.contains(r#"<Tag Name="Motor_1""#));
    assert!(xml.contains(r#"<Tag Name="Motor_1_Permit""#));
    assert!(xml.contains("XIO(Motor_1.FAULTED)OTE(Motor_1.Running)"));
}

#[test]
fn cli_writes_a_routine_only_after_successful_validation() {
    let dir = std::env::temp_dir().join(format!("ladrs-export-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let source = dir.join("input.toml");
    let tags = dir.join("tags.toml");
    let output = dir.join("Example.L5X");
    fs::write(
        &source,
        "name='Example'\nversion='36.00'\n[tags]\nlocal=[{name='Motor',type='Motor_UDT'}]\n[[rungs]]\nlogic='IF Start THEN Motor.Run'",
    )
    .unwrap();
    fs::write(
        &tags,
        "[tags]\nglobal=[{name='Start', type='BOOL'}]\n[[tags.udt]]\nname='Motor_UDT'\nmembers=[{name='Run', type='BOOL'}]",
    )
    .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ladrs"));
    command
        .arg("--path")
        .arg(&source)
        .arg("--tags")
        .arg(tags)
        .args(["--plc", "ab", "--tag-resolver", "strict", "--out"])
        .arg(&dir);
    let result = command.output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let xml = fs::read_to_string(&output).unwrap();
    Document::parse(&xml).unwrap();
    assert!(xml.contains("XIC(Start)OTE(Motor.Run);"));
    assert!(xml.contains("<DataType Name=\"Motor_UDT\""));

    fs::write(
        &source,
        "name='Example'\nversion='36.00'\n[[rungs]]\nlogic='Missing'",
    )
    .unwrap();
    assert!(!command.output().unwrap().status.success());
    assert_eq!(fs::read_to_string(output).unwrap(), xml);
    fs::remove_dir_all(dir).unwrap();
}
