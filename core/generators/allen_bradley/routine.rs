use super::{cdata, check_name, ladder::Ladder, tags};
use crate::program::Program;

/// Export one RLL routine with the tags and data types declared in the input.
/// Strict mode also resolves every rung against the declared tags.
pub fn generate_routine(program: &Program, strict: bool) -> Result<String, String> {
    let name = &program.name;
    check_name(name)?;
    let (major, minor) = revision(&program.version)?;
    let rungs = program.parse_rungs(strict)?;
    let ladder = Ladder {
        tags: &program.tags,
        major,
    };

    let mut xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<RSLogix5000Content SchemaRevision="1.0" SoftwareRevision="{major}.{minor:02}" TargetName="{name}" TargetType="Routine" TargetSubType="RLL" TargetClass="Standard" ContainsContext="true" ExportOptions="References NoRawData DecoratedData Context">
<Controller Use="Context" Name="MainController">
"#
    );

    tags::write_types(&program.tags, &mut xml)?;
    tags::write_tags(&program.tags.global, true, &mut xml);
    xml.push_str(
        r#"<Programs Use="Context">
<Program Use="Context" Name="MainProgram" Class="Standard">
"#,
    );
    tags::write_tags(&program.tags.local, false, &mut xml);
    xml.push_str(&format!(
        r#"<Routines Use="Context">
<Routine Use="Target" Name="{name}" Type="RLL">
<RLLContent>
"#
    ));

    for (index, (rung, parsed)) in rungs.iter().enumerate() {
        let text = ladder
            .generate_rung(parsed)
            .map_err(|error| format!("Failed to generate rung {}. {error}", index + 1))?;
        xml.push_str(&format!("<Rung Number=\"{index}\" Type=\"N\">\n"));
        if !rung.comment.is_empty() {
            xml.push_str(&format!("<Comment>{}</Comment>\n", cdata(&rung.comment)));
        }
        xml.push_str(&format!("<Text>{}</Text>\n</Rung>\n", cdata(&text)));
    }

    xml.push_str("</RLLContent>\n</Routine>\n</Routines>\n</Program>\n</Programs>\n</Controller>\n</RSLogix5000Content>\n");
    if xml.chars().any(|c| !matches!(c, '\t' | '\n' | '\r' | ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')) {
        return Err("A comment or literal contains a character invalid in XML".into());
    }
    Ok(xml)
}

// LADrs examples use 36.0.1. L5X stores only the major and minor parts as 36.00.
fn revision(version: &str) -> Result<(u16, u16), String> {
    let parts = version
        .split('.')
        .map(str::parse::<u16>)
        .collect::<Result<Vec<_>, _>>();
    if let Ok(parts) = parts {
        match parts.as_slice() {
            [major] => return Ok((*major, 0)),
            [major, minor] | [major, minor, _] if *minor < 100 => return Ok((*major, *minor)),
            _ => {}
        }
    }
    Err(format!(
        "Expected a Logix version such as 36.00, found '{version}'"
    ))
}
