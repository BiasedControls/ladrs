use anyhow::{Context, Result, anyhow};
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use toml::Value;

pub type Variables = HashMap<String, String>;

/// Expand a document and return its variables for any shared tag file.
pub fn preprocess<T: DeserializeOwned>(
    contents: &str,
    mut vars: Variables,
) -> Result<(T, Variables)> {
    let mut doc: toml::Table = toml::from_str(contents)?;

    if let Some(value) = doc.remove("variables") {
        let local: Variables = value
            .try_into()
            .context("expected [variables] to contain string values")?;
        vars.extend(local);
    }

    for (_, value) in &mut doc {
        expand_value(value, &vars)?;
    }

    Ok((doc.try_into()?, vars))
}

fn expand_value(value: &mut Value, vars: &Variables) -> Result<()> {
    match value {
        Value::String(text) if text.contains("{{") => *text = expand_string(text, vars)?,
        Value::Array(items) => {
            for item in items {
                expand_value(item, vars)?;
            }
        }
        Value::Table(table) => {
            for (_, item) in table {
                expand_value(item, vars)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn expand_string(input: &str, vars: &Variables) -> Result<String> {
    let mut output = String::with_capacity(input.len());
    let mut remaining = input;
    while let Some((before, after)) = remaining.split_once("{{") {
        let (name, rest) = after
            .split_once("}}")
            .ok_or_else(|| anyhow!("Unclosed variable in '{input}'"))?;
        let name = name.trim();
        let replacement = vars
            .get(name)
            .ok_or_else(|| anyhow!("Undefined variable '{name}' in '{input}'"))?;
        output.push_str(before);
        output.push_str(replacement);
        remaining = rest;
    }
    output.push_str(remaining);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_nested_strings_once_with_local_overrides() {
        let inherited = Variables::from([("motor".into(), "Motor_1".into())]);
        let source = r#"
            [variables]
            motor = "Motor_2"
            label = "{{motor}}"

            [[tags.udt]]
            members = [{ name = "{{ motor }}_Run", comment = "{{label}} for {{motor}}" }]
        "#;
        let (doc, _) = preprocess::<toml::Table>(source, inherited).unwrap();
        let member = &doc["tags"]["udt"][0]["members"][0];
        assert_eq!(member["name"].as_str(), Some("Motor_2_Run"));
        assert_eq!(member["comment"].as_str(), Some("{{motor}} for Motor_2"));
    }

    #[test]
    fn rejects_undefined_and_unclosed_placeholders() {
        for (source, expected) in [
            ("name = '{{missing}}'", "Undefined variable 'missing'"),
            ("name = '{{missing'", "Unclosed variable"),
        ] {
            let error = preprocess::<toml::Table>(source, Variables::new()).unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }
}
