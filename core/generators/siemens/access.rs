use super::{escape, interface::scalar_name};
use crate::parser::Expression;
use crate::tag::{ProjectTags, TagPart, TagPath};

pub(super) fn variable(tags: &ProjectTags, path: &TagPath, id: usize) -> Result<String, String> {
    let local = tags
        .local
        .iter()
        .any(|tag| tag.name.eq_ignore_ascii_case(&path.base));
    let scope = if local {
        "LocalVariable"
    } else {
        "GlobalVariable"
    };
    let mut xml = format!(r#"<Access Scope="{scope}" UId="{id}"><Symbol>"#);
    let mut name = &path.base;
    let mut parts = path.parts.iter().peekable();
    loop {
        xml.push_str(&format!(r#"<Component Name="{}""#, escape(name)));
        let index = parts.next_if(|part| matches!(part, TagPart::Index(_)));
        if let Some(TagPart::Bit(bit)) = parts.peek() {
            xml.push_str(&format!(r#" SliceAccessModifier="X{bit}""#));
            parts.next();
        }
        if let Some(TagPart::Index(index)) = index {
            xml.push_str(&format!(
                r#" AccessModifier="Array"><Access Scope="LiteralConstant"><Constant><ConstantType>DInt</ConstantType><ConstantValue>{index}</ConstantValue></Constant></Access></Component>"#
            ));
        } else {
            xml.push_str(" />");
        }
        match parts.next() {
            None => break,
            Some(TagPart::Member(member)) => name = member,
            _ => return Err(format!("Unsupported Siemens tag path '{path}'")),
        }
    }
    xml.push_str("</Symbol></Access>\n");
    Ok(xml)
}

pub(super) fn datatype(tags: &ProjectTags, expr: &Expression) -> Option<&'static str> {
    match expr {
        Expression::Tag(path) if matches!(path.parts.last(), Some(TagPart::Bit(_))) => Some("Bool"),
        Expression::Tag(path) => scalar_name(tags.resolve_path(path).ok()?.data_type),
        Expression::Integer(value) if value.parse::<i32>().is_err() => Some("LInt"),
        Expression::Integer(_) => Some("DInt"),
        Expression::Real(_) => Some("Real"),
        Expression::Bool(_) => Some("Bool"),
        Expression::StringLiteral(_) => Some("String"),
        _ => None,
    }
}

pub(super) fn operand(tags: &ProjectTags, expr: &Expression, id: usize) -> Result<String, String> {
    let value = match expr {
        Expression::Tag(path) => return variable(tags, path, id),
        Expression::Integer(value) | Expression::Real(value) => value.clone(),
        Expression::Bool(value) => value.to_string(),
        // The XML stores the string value without source-code delimiters.
        Expression::StringLiteral(value) => escape(value),
        _ => return Err("Expected a tag or literal as a Siemens operand".into()),
    };
    let ty = datatype(tags, expr).ok_or("Missing Siemens literal type")?;
    Ok(format!(
        "<Access Scope=\"LiteralConstant\" UId=\"{id}\"><Constant><ConstantType>{ty}</ConstantType><ConstantValue>{value}</ConstantValue></Constant></Access>\n"
    ))
}
