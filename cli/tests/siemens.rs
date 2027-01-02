use ladrs::generators::siemens::{Block, generate_block};
use ladrs::program::Program;
use roxmltree::{Document, Node};
use std::collections::HashSet;
use std::{fs, process::Command};

fn motor() -> Program {
    toml::from_str(include_str!("../../examples/siemens.toml")).unwrap()
}

fn tour() -> Program {
    toml::from_str(include_str!("../../examples/ladder_tour.toml")).unwrap()
}

fn named<'a>(node: Node<'a, 'a>, kind: &str, name: &str) -> Node<'a, 'a> {
    node.descendants()
        .find(|n| n.has_tag_name(kind) && n.attribute("Name") == Some(name))
        .unwrap_or_else(|| panic!("Missing {kind} {name}"))
}

#[test]
fn fc_and_fb_use_different_local_storage_and_the_same_global_symbols() {
    let mut program = motor();
    program.rungs[0].comment = "Check <request> & stop ]]>".into();
    for block in [Block::Fc, Block::Fb] {
        let xml = generate_block(&program, block, true).unwrap();
        let doc = Document::parse(&xml).unwrap();
        let root = doc.root_element();
        assert!(root.has_tag_name("Document"));
        let kind = if block == Block::Fc {
            "SW.Blocks.FC"
        } else {
            "SW.Blocks.FB"
        };
        assert!(root.children().any(|n| n.has_tag_name(kind)));
        let section = if block == Block::Fc { "Temp" } else { "Static" };
        let local = named(root, "Member", "Requested");
        assert_eq!(local.parent(), Some(named(root, "Section", section)));
        assert_eq!(local.attribute("Datatype"), Some("Bool"));
        assert_eq!(
            doc.descendants()
                .any(|n| n.attribute("Datatype") == Some("Void")),
            block == Block::Fc
        );
        assert!(
            !doc.descendants()
                .any(|n| n.has_tag_name("Member") && n.attribute("Name") == Some("MotorData"))
        );
        for (tag, scope) in [
            ("Requested", "LocalVariable"),
            ("MotorData", "GlobalVariable"),
        ] {
            let symbol = named(root, "Component", tag).parent().unwrap();
            assert_eq!(symbol.parent().unwrap().attribute("Scope"), Some(scope));
        }
        assert_eq!(
            doc.descendants()
                .find(|n| n.has_tag_name("Text"))
                .unwrap()
                .text(),
            Some(program.rungs[0].comment.as_str())
        );
        assert_eq!(
            named(root, "Component", "Faults").attribute("AccessModifier"),
            Some("Array")
        );
    }
}

#[test]
fn db_supports_tags_only_and_nested_arrays_without_ladder_code() {
    let mut program: Program =
        toml::from_str(include_str!("../../examples/siemens_db.toml")).unwrap();
    assert!(program.rungs.is_empty());
    program.version = "V16".into();
    let tour_tags = tour().tags;
    program.tags.local.push(tour_tags.global.last().unwrap().clone());
    program.tags.udts.extend(tour_tags.udts);
    program.tags.local[0].comment = Some("Part <1> & \"test\"".into());
    let xml = generate_block(&program, Block::Db, true).unwrap();
    let doc = Document::parse(&xml).unwrap();
    let root = doc.root_element();
    assert!(
        root.children()
            .any(|n| n.has_tag_name("SW.Blocks.GlobalDB"))
    );
    assert!(xml.contains("<Engineering version=\"V16\""));
    assert!(xml.contains("<ProgrammingLanguage>DB</ProgrammingLanguage>"));
    assert!(!xml.contains("CompileUnit"));
    let section = named(root, "Section", "Static");
    assert_eq!(
        section.tag_name().namespace(),
        Some("http://www.siemens.com/automation/Openness/SW/Interface/v4")
    );
    let stations = named(section, "Member", "Stations");
    assert_eq!(
        stations.attribute("Datatype"),
        Some("Array[0..1] of Struct")
    );
    let readers = named(stations, "Member", "Readers");
    assert_eq!(
        named(readers, "Member", "Faults").attribute("Datatype"),
        Some("Array[0..1] of DInt")
    );
    assert!(stations.descendants().any(|n| n.has_tag_name("MultiLanguageText") && n.text() == Some("Part <1> & \"test\"")));
}

#[test]
fn tour_networks_have_unique_ids_and_resolvable_wire_endpoints() {
    let xml = generate_block(&tour(), Block::Fb, true).unwrap();
    let doc = Document::parse(&xml).unwrap();
    let mut ids = HashSet::new();
    for id in doc.descendants().filter_map(|n| n.attribute("ID")) {
        assert!(ids.insert(id));
    }
    let units: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("SW.Blocks.CompileUnit"))
        .collect();
    assert_eq!(units.len(), 17);
    // The last rung is a standalone NOP.
    assert!(!units[16].descendants().any(|n| n.has_tag_name("FlgNet")));
    for unit in &units[..16] {
        let net = unit
            .descendants()
            .find(|n| n.has_tag_name("FlgNet"))
            .unwrap();
        assert_eq!(
            net.tag_name().namespace(),
            Some("http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v4")
        );
        assert_eq!(
            net.descendants()
                .filter(|n| n.has_tag_name("Powerrail"))
                .count(),
            1
        );
        let mut ids = HashSet::new();
        let mut pins = HashSet::new();
        for item in net.descendants().filter(|n| {
            n.has_tag_name("Part")
                || n.has_tag_name("Wire")
                || n.has_tag_name("Access") && n.has_attribute("UId")
        }) {
            assert!(ids.insert(item.attribute("UId").unwrap()));
        }
        for wire in net.descendants().filter(|n| n.has_tag_name("Wire")) {
            assert!(wire.children().filter(Node::is_element).count() >= 2);
            for endpoint in wire.children().filter(|n| n.has_attribute("UId")) {
                let id = endpoint.attribute("UId").unwrap();
                let kind = if endpoint.has_tag_name("IdentCon") {
                    "Access"
                } else {
                    "Part"
                };
                assert!(
                    net.descendants()
                        .any(|n| n.has_tag_name(kind) && n.attribute("UId") == Some(id))
                );
                assert!(
                    pins.insert((id, endpoint.attribute("Name"))),
                    "pin wired twice"
                );
            }
        }
    }
    assert_eq!(
        named(units[6], "Component", "Faults").attribute("SliceAccessModifier"),
        Some("X15")
    );
    assert_eq!(
        units[6]
            .descendants()
            .filter(|n| n.has_tag_name("Negated"))
            .count(),
        2
    );
    assert_eq!(
        units[7]
            .descendants()
            .filter(|n| n.attribute("Name") == Some("Contact"))
            .count(),
        4
    );
    assert_eq!(
        named(units[12], "Part", "Move").attribute("DisabledENO"),
        Some("true")
    );
    assert_eq!(
        named(units[14], "TemplateValue", "SrcType").text(),
        Some("Real")
    );
    named(units[14], "Part", "Lt");
}

#[test]
fn parallel_contacts_join_once_and_both_coils_share_the_result() {
    let mut program = motor();
    program.rungs.truncate(1);
    program.rungs[0].logic = "IF A AND [NOT B OR C] THEN [SET X, RESET Y]".into();
    let xml = generate_block(&program, Block::Fc, false).unwrap();
    let doc = Document::parse(&xml).unwrap();
    let parts: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("Part"))
        .collect();
    let names: Vec<_> = parts.iter().map(|n| n.attribute("Name").unwrap()).collect();
    assert_eq!(
        names,
        ["Contact", "Contact", "Contact", "O", "SCoil", "RCoil"]
    );
    assert!(parts[1].children().any(|n| n.has_tag_name("Negated")));
    assert_eq!(named(parts[3], "TemplateValue", "Card").text(), Some("2"));
    let wire = |part: usize, pin: &str| {
        doc.descendants()
            .find(|n| {
                n.has_tag_name("NameCon")
                    && n.attribute("UId") == parts[part].attribute("UId")
                    && n.attribute("Name") == Some(pin)
            })
            .unwrap()
            .parent()
            .unwrap()
    };
    assert_eq!(wire(0, "out"), wire(1, "in"));
    assert_eq!(wire(0, "out"), wire(2, "in"));
    assert_eq!(wire(1, "out"), wire(3, "in1"));
    assert_eq!(wire(2, "out"), wire(3, "in2"));
    assert_eq!(wire(3, "out"), wire(4, "in"));
    assert_eq!(wire(3, "out"), wire(5, "in"));
}

#[test]
fn strict_mode_checks_word_slices_and_preserves_string_values() {
    let program: Program = toml::from_str(
        r#"
name = "1110_Test"
version = "18"
[tags]
local = [
    { name = "Mode", type = "STRING" },
    { name = "Flags", type = "DWORD", length = 2 },
]
[[rungs]]
logic = "IF Mode == 'A & B < C' THEN SET Flags[1].31"
"#,
    )
    .unwrap();
    let xml = generate_block(&program, Block::Fb, true).unwrap();
    let doc = Document::parse(&xml).unwrap();
    let flags = named(doc.root_element(), "Component", "Flags");
    assert_eq!(flags.attribute("SliceAccessModifier"), Some("X31"));
    assert_eq!(flags.attribute("AccessModifier"), Some("Array"));
    assert!(
        flags
            .descendants()
            .any(|n| n.has_tag_name("ConstantValue") && n.text() == Some("1"))
    );
    assert!(
        doc.descendants()
            .any(|n| n.has_tag_name("ConstantValue") && n.text() == Some("A & B < C"))
    );
}

#[test]
fn reports_invalid_declarations_and_unsupported_instructions() {
    let mut program = motor();
    program.rungs[1].logic = "IF Requested THEN CustomBlock(MotorData)".into();
    let error = generate_block(&program, Block::Fb, true).unwrap_err();
    assert!(error.contains("rung 2") && error.contains("CustomBlock"));
    program.tags.local[0].length = Some(0);
    assert!(
        generate_block(&program, Block::Db, true)
            .unwrap_err()
            .contains("positive length")
    );
    program.tags.local[0].length = None;
    program.tags.local.push(program.tags.local[0].clone());
    assert!(
        generate_block(&program, Block::Db, true)
            .unwrap_err()
            .contains("Duplicate")
    );
    program.name = "../Escape".into();
    assert!(
        generate_block(&program, Block::Fc, false)
            .unwrap_err()
            .contains("block name")
    );
}

#[test]
fn cli_selects_block_and_validates_before_writing() {
    let dir = std::env::temp_dir().join(format!("ladrs-siemens-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let source = dir.join("program.toml");
    let tags = dir.join("tags.toml");
    fs::write(
        &source,
        "name='Demo'\nversion='18'\n[[rungs]]\nlogic='IF Start THEN Run'",
    )
    .unwrap();
    fs::write(
        &tags,
        "[tags]\nglobal=[{name='Start', type='BOOL'}, {name='Run', type='BOOL'}]",
    )
    .unwrap();
    let command = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ladrs"));
        cmd.arg("--path")
            .arg(&source)
            .arg("--tags")
            .arg(&tags)
            .args(["--plc", "siemens", "--tag-resolver", "strict", "--out"]);
        cmd
    };
    for (args, file, kind) in [
        (vec![], "FC_Demo.xml", "SW.Blocks.FC"),
        (vec!["--block", "fb"], "FB_Demo.xml", "SW.Blocks.FB"),
        (vec!["--block", "db"], "DB_Demo.xml", "SW.Blocks.GlobalDB"),
    ] {
        let result = command().arg(&dir).args(args).output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let xml = fs::read_to_string(dir.join(file)).unwrap();
        let doc = Document::parse(&xml).unwrap();
        assert!(doc.descendants().any(|n| n.has_tag_name(kind)));
    }
    let output = dir.join("Custom.XML");
    assert!(command().arg(&output).output().unwrap().status.success());
    let previous = fs::read_to_string(&output).unwrap();
    let wrong_extension = command().arg(dir.join("Wrong.L5X")).output().unwrap();
    assert!(!wrong_extension.status.success());
    let wrong_plc = Command::new(env!("CARGO_BIN_EXE_ladrs"))
        .arg("--path")
        .arg(&source)
        .args(["--block", "fc"])
        .output()
        .unwrap();
    assert!(!wrong_plc.status.success());
    assert!(String::from_utf8_lossy(&wrong_plc.stderr).contains("--plc siemens"));
    fs::write(
        &source,
        "name='Demo'\nversion='18'\n[[rungs]]\nlogic='Missing'",
    )
    .unwrap();
    let failure = command().arg(&output).output().unwrap();
    assert!(!failure.status.success());
    assert!(String::from_utf8_lossy(&failure.stderr).contains("Missing"));
    assert_eq!(fs::read_to_string(&output).unwrap(), previous);
    fs::remove_dir_all(dir).unwrap();
}
