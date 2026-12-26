//! TIA Portal Openness XML. Each document contains one block.
mod access;
mod interface;
mod ladder;

use crate::program::Program;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Fc,
    Fb,
    Db,
}

impl FromStr for Block {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        match value.to_ascii_lowercase().as_str() {
            "fc" => Ok(Self::Fc),
            "fb" => Ok(Self::Fb),
            "db" => Ok(Self::Db),
            _ => Err(format!("Expected fc, fb or db, found '{value}'")),
        }
    }
}

impl Block {
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Fc => "FC",
            Self::Fb => "FB",
            Self::Db => "DB",
        }
    }
}

/// Generate one LAD function, function block or global data block.
/// A DB uses only the declarations. Strict mode checks references in code blocks.
pub fn generate_block(program: &Program, block: Block, strict: bool) -> Result<String, String> {
    let name = &program.name;
    if name.trim().is_empty()
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
    {
        return Err(format!("Invalid Siemens block name '{name}'"));
    }

    let object = if block == Block::Db {
        "GlobalDB"
    } else {
        block.prefix()
    };
    let language = if block == Block::Db { "DB" } else { "LAD" };
    // Use the V18 format for shared inputs (including Logix version numbers).
    let version = program
        .version
        .trim_start_matches(['v', 'V'])
        .split('.')
        .next();
    let v16 = version == Some("16");
    let engineering = if v16 { "V16" } else { "V18" };
    let interface_version = if v16 { 4 } else { 5 };
    let mut xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Document>
<Engineering version="{engineering}" />
<SW.Blocks.{object} ID="0">
<AttributeList>
<AutoNumber>true</AutoNumber>
<Interface>
<Sections xmlns="http://www.siemens.com/automation/Openness/SW/Interface/v{interface_version}">
"#
    );
    interface::write_sections(&mut xml, block, &program.tags)?;
    xml.push_str("</Sections>\n</Interface>\n");
    if block != Block::Db {
        xml.push_str("<IsIECCheckEnabled>false</IsIECCheckEnabled>\n");
    }
    xml.push_str(&format!(
        "<MemoryLayout>Optimized</MemoryLayout>\n<Name>{}</Name>\n<ProgrammingLanguage>{language}</ProgrammingLanguage>\n</AttributeList>\n<ObjectList>\n",
        escape(name)
    ));

    if block != Block::Db {
        for (index, (rung, parsed)) in program.parse_rungs(strict)?.iter().enumerate() {
            let network = ladder::generate(&parsed.logic, &program.tags)
                .map_err(|error| format!("Failed to generate rung {}. {error}", index + 1))?;
            // Object IDs are hexadecimal and unique across the whole document.
            let id = 1 + index * 3;
            xml.push_str(&format!(
                r#"<SW.Blocks.CompileUnit ID="{id:X}" CompositionName="CompileUnits">
<AttributeList>
<NetworkSource>{network}</NetworkSource>
<ProgrammingLanguage>LAD</ProgrammingLanguage>
</AttributeList>
"#
            ));
            if !rung.comment.is_empty() {
                xml.push_str(&format!(
                    r#"<ObjectList>
<MultilingualText ID="{:X}" CompositionName="Comment">
<ObjectList>
<MultilingualTextItem ID="{:X}" CompositionName="Items">
<AttributeList><Culture>en-US</Culture><Text>{}</Text></AttributeList>
</MultilingualTextItem>
</ObjectList>
</MultilingualText>
</ObjectList>
"#,
                    id + 1,
                    id + 2,
                    escape(&rung.comment)
                ));
            }
            xml.push_str("</SW.Blocks.CompileUnit>\n");
        }
    }
    xml.push_str(&format!(
        "</ObjectList>\n</SW.Blocks.{object}>\n</Document>\n"
    ));
    if xml.chars().any(|c| matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')) {
        return Err("A name, comment or literal contains a character invalid in XML".into());
    }
    Ok(xml)
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
