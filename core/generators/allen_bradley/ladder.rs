use crate::parser::{Action, Expression, ParsedRung};

pub(super) fn generate_rung(rung: &ParsedRung) -> Result<String, String> {
    let mut output = String::new();
    generate_expression(&rung.logic, &mut output)?;
    output.push(';');
    Ok(output)
}

fn generate_expression(expression: &Expression, output: &mut String) -> Result<(), String> {
    match expression {
        Expression::Tag(path) {

    }

    }
}
