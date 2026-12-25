mod ladder;
mod routine;
mod tags;

pub use routine::generate_routine;

// Routine, tag and type names go into XML attributes and must be Logix identifiers.
fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 40
        || name.starts_with(|c: char| c.is_ascii_digit())
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!("Invalid Allen-Bradley identifier '{name}'"));
    }
    Ok(())
}

fn cdata(value: &str) -> String {
    // Split a literal CDATA terminator across two adjacent sections.
    format!("<![CDATA[{}]]>", value.replace("]]>", "]]]]><![CDATA[>"))
}
