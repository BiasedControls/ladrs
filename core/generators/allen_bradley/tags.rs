use super::{cdata, check_name};
use crate::tag::{DataType, ProjectTags, Tag};
use std::collections::HashSet;

/// Inline members define a UDT. Emit each definition once, children before parents.
pub(super) fn write_types(tags: &ProjectTags, xml: &mut String) -> Result<(), String> {
    let mut types = Vec::new();
    collect_types(&tags.global, &mut types)?;
    collect_types(&tags.local, &mut types)?;
    if !types.is_empty() {
        xml.push_str("<DataTypes Use=\"Context\">\n");
        for tag in types {
            write_type(tag, xml);
        }
        xml.push_str("</DataTypes>\n");
    }
    Ok(())
}

fn collect_types<'a>(tags: &'a [Tag], types: &mut Vec<&'a Tag>) -> Result<(), String> {
    let mut names = HashSet::new();
    for tag in tags {
        check_name(&tag.name)?;
        check_name(&tag.data_type)?;
        if !names.insert(tag.name.to_ascii_uppercase()) {
            return Err(format!("Duplicate tag or member '{}'", tag.name));
        }
        if tag.length == Some(0) {
            return Err(format!("Array '{}' must have a positive length", tag.name));
        }
        if DataType::from_str(&tag.data_type).is_ok() {
            if !tag.members.is_empty() {
                return Err(format!(
                    "Scalar type '{}' cannot have members",
                    tag.data_type
                ));
            }
            continue;
        }
        if tag.members.is_empty() {
            return Err(format!(
                "Missing members for UDT '{}' on '{}'",
                tag.data_type, tag.name
            ));
        }
        collect_types(&tag.members, types)?;
        if let Some(previous) = types
            .iter()
            .find(|t| t.data_type.eq_ignore_ascii_case(&tag.data_type))
        {
            // Nested types were already checked. Comments and instance names don't change layout.
            let same_layout = previous.members.len() == tag.members.len()
                && previous.members.iter().zip(&tag.members).all(|(a, b)| {
                    a.name.eq_ignore_ascii_case(&b.name)
                        && a.data_type.eq_ignore_ascii_case(&b.data_type)
                        && a.length == b.length
                });
            if !same_layout {
                return Err(format!(
                    "Conflicting definitions for UDT '{}'",
                    tag.data_type
                ));
            }
        } else {
            types.push(tag);
        }
    }
    Ok(())
}

fn type_name(tag: &Tag) -> String {
    if !tag.members.is_empty() {
        return tag.data_type.clone();
    }

    // Handle that we don't have bytes
    if tag.data_type.eq_ignore_ascii_case("BYTE") {
        return "USINT".into();
    }

    tag.data_type.to_ascii_uppercase()
}

// Logix allocates BOOL arrays in groups of 32. Keep source bounds for validation.
fn array_length(tag: &Tag) -> Option<usize> {
    let length = tag.length?;
    if tag.data_type.eq_ignore_ascii_case("BOOL") {
        Some(length.next_multiple_of(32))
    } else {
        Some(length)
    }
}

fn radix(data_type: &str) -> &'static str {
    match data_type {
        "REAL" | "LREAL" => "Float",
        "BOOL" | "SINT" | "INT" | "DINT" | "LINT" | "USINT" | "UINT" | "UDINT" | "ULINT" => {
            "Decimal"
        }
        _ => "NullType",
    }
}

fn description(tag: &Tag, xml: &mut String) {
    if let Some(comment) = &tag.comment {
        xml.push_str(&format!("<Description>{}</Description>\n", cdata(comment)));
    }
}

fn write_type(tag: &Tag, xml: &mut String) {
    let name = &tag.data_type;
    xml.push_str(&format!(
        "<DataType Name=\"{name}\" Family=\"NoFamily\" Class=\"User\">\n<Members>\n"
    ));
    let mut host = String::new();
    let mut bit = 0;
    for (index, member) in tag.members.iter().enumerate() {
        let mut ty = type_name(member);
        let style = radix(&ty);
        let dimension = array_length(member).unwrap_or(0);
        let mut target = String::new();

        // Each run of up to eight scalar BOOLs shares one hidden storage byte.
        if ty == "BOOL" && dimension == 0 {
            if bit == 0 {
                host = format!("ZZZZZZZZZZ{:.10}{index}", name);
                xml.push_str(&format!(r#"<Member Name="{host}" DataType="SINT" Dimension="0" Radix="Decimal" Hidden="true" ExternalAccess="Read/Write"/>
"#));
            }
            ty = "BIT".into();
            target = format!(" Target=\"{host}\" BitNumber=\"{bit}\"");
            bit = (bit + 1) % 8;
        } else {
            bit = 0;
        }

        xml.push_str(&format!(r#"<Member Name="{}" DataType="{ty}" Dimension="{dimension}" Radix="{style}" Hidden="false"{target} ExternalAccess="Read/Write""#, member.name));
        if member.comment.is_some() {
            xml.push_str(">\n");
            description(member, xml);
            xml.push_str("</Member>\n");
        } else {
            xml.push_str("/>\n");
        }
    }
    xml.push_str("</Members>\n</DataType>\n");
}

pub(super) fn write_tags(tags: &[Tag], global: bool, xml: &mut String) {
    if tags.is_empty() {
        return;
    }
    xml.push_str("<Tags Use=\"Context\">\n");
    let class = if global { " Class=\"Standard\"" } else { "" };
    for tag in tags {
        let ty = type_name(tag);
        xml.push_str(&format!(
            r#"<Tag Name="{}"{class} TagType="Base" DataType="{ty}""#,
            tag.name
        ));
        if let Some(length) = array_length(tag) {
            xml.push_str(&format!(" Dimensions=\"{length}\""));
        }
        if radix(&ty) != "NullType" {
            xml.push_str(&format!(" Radix=\"{}\"", radix(&ty)));
        }
        xml.push_str(" Constant=\"false\" ExternalAccess=\"Read/Write\">\n");
        description(tag, xml);
        if ty == "STRING" && tag.length.is_none() {
            xml.push_str("<Data Format=\"String\" Length=\"0\"><![CDATA['']]></Data>\n");
        } else {
            xml.push_str("<Data Format=\"Decorated\">\n");
            write_value(tag, false, xml);
            xml.push_str("</Data>\n");
        }
        xml.push_str("</Tag>\n");
    }
    xml.push_str("</Tags>\n");
}

// The TOML declares types, so initialize each visible field to zero or an empty string.
fn write_value(tag: &Tag, member: bool, xml: &mut String) {
    let ty = type_name(tag);
    let mut attrs = format!("DataType=\"{ty}\"");
    let suffix = if member {
        attrs = format!("Name=\"{}\" {attrs}", tag.name);
        "Member"
    } else {
        ""
    };
    let style = radix(&ty);
    let value = if style == "Float" { "0.0" } else { "0" };
    if style != "NullType" && !(member && ty == "BOOL") {
        attrs.push_str(&format!(" Radix=\"{style}\""));
    }

    if let Some(length) = array_length(tag) {
        xml.push_str(&format!(
            "<Array{suffix} {attrs} Dimensions=\"{length}\">\n"
        ));
        for i in 0..length {
            if style == "NullType" {
                xml.push_str(&format!("<Element Index=\"[{i}]\">\n"));
                write_structure(tag, "", &format!("DataType=\"{ty}\""), xml);
                xml.push_str("</Element>\n");
            } else {
                xml.push_str(&format!("<Element Index=\"[{i}]\" Value=\"{value}\"/>\n"));
            }
        }
        xml.push_str(&format!("</Array{suffix}>\n"));
    } else if style == "NullType" {
        write_structure(tag, suffix, &attrs, xml);
    } else {
        xml.push_str(&format!("<DataValue{suffix} {attrs} Value=\"{value}\"/>\n"));
    }
}

fn write_structure(tag: &Tag, suffix: &str, attrs: &str, xml: &mut String) {
    xml.push_str(&format!("<Structure{suffix} {attrs}>\n"));
    if tag.data_type.eq_ignore_ascii_case("STRING") {
        xml.push_str(
            r#"<DataValueMember Name="LEN" DataType="DINT" Radix="Decimal" Value="0"/>
<DataValueMember Name="DATA" DataType="STRING" Radix="ASCII"><![CDATA[]]></DataValueMember>
"#,
        );
    }
    for member in &tag.members {
        write_value(member, true, xml);
    }
    xml.push_str(&format!("</Structure{suffix}>\n"));
}
