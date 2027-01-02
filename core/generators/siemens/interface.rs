use super::{Block, escape};
use crate::tag::{ProjectTags, Tag};
use std::collections::HashSet;

pub(super) fn write_sections(
    xml: &mut String,
    block: Block,
    tags: &ProjectTags,
) -> Result<(), String> {
    // Check for cycles before expanding the shared definitions as inline structures.
    tags.ordered_udts()?;
    if block == Block::Db {
        xml.push_str("<Section Name=\"Static\">\n");
        write_members(xml, tags, tags.global.iter().chain(&tags.local))?;
        xml.push_str("</Section>\n");
        return Ok(());
    }

    xml.push_str(
        "<Section Name=\"Input\" />\n<Section Name=\"Output\" />\n<Section Name=\"InOut\" />\n",
    );
    let section = if block == Block::Fb { "Static" } else { "Temp" };
    xml.push_str(&format!("<Section Name=\"{section}\">\n"));
    write_members(xml, tags, &tags.local)?;
    xml.push_str("</Section>\n");

    if block == Block::Fb {
        xml.push_str("<Section Name=\"Temp\" />\n");
    }

    xml.push_str("<Section Name=\"Constant\" />\n");

    if block == Block::Fc {
        xml.push_str("<Section Name=\"Return\"><Member Name=\"Ret_Val\" Datatype=\"Void\" Accessibility=\"Public\" /></Section>\n");
    }

    Ok(())
}

fn write_members<'a>(
    xml: &mut String,
    project: &ProjectTags,
    tags: impl IntoIterator<Item = &'a Tag>,
) -> Result<(), String> {
    let mut names = HashSet::new();

    for tag in tags {
        let name = &tag.name;
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            return Err(format!("Invalid Siemens member name '{name}'"));
        }

        if !names.insert(name.to_ascii_uppercase()) {
            return Err(format!("Duplicate tag or member '{name}'"));
        }

        // Inline structures are self-contained and don't require a separate PLC data type.
        let udt = project.find_udt(&tag.data_type);
        let datatype = match (scalar_name(&tag.data_type), udt) {
            (Some(scalar), None) => scalar,
            (Some(scalar), Some(_)) => {
                return Err(format!("Scalar type '{scalar}' cannot have members"));
            }
            (None, Some(_)) => "Struct",
            (None, None) => {
                return Err(format!(
                    "Unsupported Siemens type '{}' on '{name}'",
                    tag.data_type
                ));
            }
        };

        let datatype = match tag.length {
            Some(0) => return Err(format!("Array '{name}' must have a positive length")),
            Some(length) => format!("Array[0..{}] of {datatype}", length - 1),
            None => datatype.to_owned(),
        };

        xml.push_str(&format!(
            "<Member Name=\"{}\" Datatype=\"{datatype}\">\n",
            escape(name)
        ));

        if let Some(comment) = &tag.comment {
            xml.push_str(&format!(
                "<Comment><MultiLanguageText Lang=\"en-US\">{}</MultiLanguageText></Comment>\n",
                escape(comment)
            ));
        }

        if let Some(udt) = udt {
            write_members(xml, project, udt.members())?;
        }
        xml.push_str("</Member>\n");
    }
    Ok(())
}

pub(super) fn scalar_name(name: &str) -> Option<&'static str> {
    [
        "Bool", "Byte", "Word", "DWord", "LWord", "SInt", "USInt", "Int", "UInt", "DInt", "UDInt",
        "LInt", "ULInt", "Real", "LReal", "String", "Time",
    ]
    .into_iter()
    .find(|ty| ty.eq_ignore_ascii_case(name))
}
