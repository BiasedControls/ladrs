use super::{cdata, check_name};
use crate::tag::{DataType, ProjectTags, Tag, UserDefinedType};
use std::collections::HashSet;

/// Emit each declared UDT once, children before parents.
pub(super) fn write_types(tags: &ProjectTags, xml: &mut String) -> Result<(), String> {
    let types = tags.ordered_udts()?;
    if !types.is_empty() {
        xml.push_str("<DataTypes Use=\"Context\">\n");
        for udt in types {
            check_name(udt.name())?;
            if DataType::from_str(udt.name()).is_ok() {
                return Err(format!("UDT '{}' conflicts with a scalar type", udt.name()));
            }
            if udt.members().is_empty() {
                return Err(format!("Missing members for UDT '{}'", udt.name()));
            }
            write_type(tags, udt, xml)?;
        }
        xml.push_str("</DataTypes>\n");
    }
    Ok(())
}

// Controller tags, program tags and each UDT have separate name scopes.
fn check_declarations(declarations: &[Tag]) -> Result<(), String> {
    let mut names = HashSet::new();
    for tag in declarations {
        check_name(&tag.name)?;
        check_name(&tag.data_type)?;
        if !names.insert(tag.name.to_ascii_uppercase()) {
            return Err(format!("Duplicate tag or member '{}'", tag.name));
        }
        if tag.length == Some(0) {
            return Err(format!("Array '{}' must have a positive length", tag.name));
        }
    }
    Ok(())
}

enum LogixType<'a> {
    Scalar(String),
    Udt(&'a UserDefinedType),
}

impl<'a> LogixType<'a> {
    fn resolve(tags: &'a ProjectTags, tag: &Tag) -> Result<Self, String> {
        match DataType::from_str(&tag.data_type) {
            Ok(DataType::Byte) => Ok(Self::Scalar("USINT".into())),
            Ok(_) => Ok(Self::Scalar(tag.data_type.to_ascii_uppercase())),
            Err(_) => tags.find_udt(&tag.data_type).map(Self::Udt).ok_or_else(|| {
                format!("Unknown Allen-Bradley type '{}' on '{}'", tag.data_type, tag.name)
            }),
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Scalar(name) => name,
            Self::Udt(udt) => udt.name(),
        }
    }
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

fn description(comment: &Option<String>, xml: &mut String) {
    if let Some(comment) = comment {
        xml.push_str(&format!("<Description>{}</Description>\n", cdata(comment)));
    }
}

fn write_type(tags: &ProjectTags, udt: &UserDefinedType, xml: &mut String) -> Result<(), String> {
    check_declarations(udt.members())?;
    let name = udt.name();
    xml.push_str(&format!(
        "<DataType Name=\"{name}\" Family=\"NoFamily\" Class=\"User\">\n"
    ));
    description(udt.comment(), xml);
    xml.push_str("<Members>\n");
    let mut host = String::new();
    let mut bit = 0;
    for (index, member) in udt.members().iter().enumerate() {
        let resolved = LogixType::resolve(tags, member)?;
        let mut ty = resolved.name();
        let style = radix(ty);
        let dimension = array_length(member).unwrap_or(0);
        let mut target = String::new();

        // Each run of up to eight scalar BOOLs shares one hidden storage byte.
        if ty == "BOOL" && dimension == 0 {
            if bit == 0 {
                host = format!("ZZZZZZZZZZ{:.10}{index}", name);
                xml.push_str(&format!(r#"<Member Name="{host}" DataType="SINT" Dimension="0" Radix="Decimal" Hidden="true" ExternalAccess="Read/Write"/>
"#));
            }
            ty = "BIT";
            target = format!(" Target=\"{host}\" BitNumber=\"{bit}\"");
            bit = (bit + 1) % 8;
        } else {
            bit = 0;
        }

        xml.push_str(&format!(r#"<Member Name="{}" DataType="{ty}" Dimension="{dimension}" Radix="{style}" Hidden="false"{target} ExternalAccess="Read/Write""#, member.name));
        if member.comment.is_some() {
            xml.push_str(">\n");
            description(&member.comment, xml);
            xml.push_str("</Member>\n");
        } else {
            xml.push_str("/>\n");
        }
    }
    xml.push_str("</Members>\n</DataType>\n");
    Ok(())
}

pub(super) fn write_tags(tags: &ProjectTags, global: bool, xml: &mut String) -> Result<(), String> {
    let declarations = if global { &tags.global } else { &tags.local };
    if declarations.is_empty() {
        return Ok(());
    }
    check_declarations(declarations)?;
    xml.push_str("<Tags Use=\"Context\">\n");
    let class = if global { " Class=\"Standard\"" } else { "" };
    for tag in declarations {
        let resolved = LogixType::resolve(tags, tag)?;
        let ty = resolved.name();
        xml.push_str(&format!(
            r#"<Tag Name="{}"{class} TagType="Base" DataType="{ty}""#,
            tag.name
        ));
        if let Some(length) = array_length(tag) {
            xml.push_str(&format!(" Dimensions=\"{length}\""));
        }
        if radix(ty) != "NullType" {
            xml.push_str(&format!(" Radix=\"{}\"", radix(ty)));
        }
        xml.push_str(" Constant=\"false\" ExternalAccess=\"Read/Write\">\n");
        description(&tag.comment, xml);
        if ty == "STRING" && tag.length.is_none() {
            xml.push_str("<Data Format=\"String\" Length=\"0\"><![CDATA['']]></Data>\n");
        } else {
            xml.push_str("<Data Format=\"Decorated\">\n");
            write_value(tags, tag, &resolved, false, xml)?;
            xml.push_str("</Data>\n");
        }
        xml.push_str("</Tag>\n");
    }
    xml.push_str("</Tags>\n");
    Ok(())
}

// The TOML declares types, so initialize each visible field to zero or an empty string.
fn write_value(tags: &ProjectTags, tag: &Tag, resolved: &LogixType, member: bool, xml: &mut String) -> Result<(), String> {
    let ty = resolved.name();
    let mut attrs = format!("DataType=\"{ty}\"");
    let suffix = if member {
        attrs = format!("Name=\"{}\" {attrs}", tag.name);
        "Member"
    } else {
        ""
    };
    let style = radix(ty);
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
                write_structure(tags, resolved, "", &format!("DataType=\"{ty}\""), xml)?;
                xml.push_str("</Element>\n");
            } else {
                xml.push_str(&format!("<Element Index=\"[{i}]\" Value=\"{value}\"/>\n"));
            }
        }
        xml.push_str(&format!("</Array{suffix}>\n"));
    } else if style == "NullType" {
        write_structure(tags, resolved, suffix, &attrs, xml)?;
    } else {
        xml.push_str(&format!("<DataValue{suffix} {attrs} Value=\"{value}\"/>\n"));
    }
    Ok(())
}

fn write_structure(tags: &ProjectTags, resolved: &LogixType, suffix: &str, attrs: &str, xml: &mut String) -> Result<(), String> {
    xml.push_str(&format!("<Structure{suffix} {attrs}>\n"));
    if let LogixType::Udt(udt) = resolved {
        for member in udt.members() {
            let ty = LogixType::resolve(tags, member)?;
            write_value(tags, member, &ty, true, xml)?;
        }
    } else {
        xml.push_str(
            r#"<DataValueMember Name="LEN" DataType="DINT" Radix="Decimal" Value="0"/>
<DataValueMember Name="DATA" DataType="STRING" Radix="ASCII"><![CDATA[]]></DataValueMember>
"#,
        );
    }
    xml.push_str(&format!("</Structure{suffix}>\n"));
    Ok(())
}
