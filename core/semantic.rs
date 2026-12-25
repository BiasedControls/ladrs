use crate::parser::{Action, Expression, ParsedRung};
use crate::tag::ProjectTags;

/// Resolve all tag references in a rung, including arguments of nested calls.
pub fn validate_paths(rung: &ParsedRung, tags: &ProjectTags) -> Result<(), String> {
    validate_expression(&rung.condition, tags)?;

    let target = match &rung.action {
        Action::Set(path) | Action::Reset(path) | Action::Energize(path) => path,
    };
    tags.resolve_path(target)?;
    Ok(())
}

fn validate_expression(expr: &Expression, tags: &ProjectTags) -> Result<(), String> {
    match expr {
        Expression::Tag(path) => {
            tags.resolve_path(path)?;
        }
        Expression::Series { instructions } => {
            for instruction in instructions {
                validate_expression(instruction, tags)?;
            }
        }
        Expression::Branch { levels } => {
            for level in levels {
                validate_expression(level, tags)?;
            }
        }
        Expression::Not(inner) => validate_expression(inner, tags)?,
        Expression::Call { arguments, .. } => {
            for argument in arguments {
                validate_expression(argument, tags)?;
            }
        }
        Expression::Integer(_)
        | Expression::Real(_)
        | Expression::Bool(_)
        | Expression::StringLiteral(_) => {}
    }
    Ok(())
}
