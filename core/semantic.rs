use crate::parser::{Action, Expression, ParsedRung};
use crate::tag::ProjectTags;

impl Expression {
    /// A branch that rejoins a series can share the action at the end of that series.
    pub fn ends_in_action(&self) -> bool {
        match self {
            Expression::Action(_) => true,
            Expression::Series { instructions } => {
                instructions.last().is_some_and(Expression::ends_in_action)
            }
            Expression::Branch { levels } => {
                !levels.is_empty() && levels.iter().all(Expression::ends_in_action)
            }
            _ => false,
        }
    }
}

// These rules apply even when the CLI skips tag resolution.
pub(crate) fn validate_logic(logic: &Expression) -> Result<(), String> {
    if !logic.ends_in_action() {
        return Err("Expected THEN and an action at the end of every rung path".into());
    }
    validate_expression(logic, None, true)
}

/// Resolve every condition, output target and call argument in the rung.
pub fn validate_paths(rung: &ParsedRung, tags: &ProjectTags) -> Result<(), String> {
    validate_expression(&rung.logic, Some(tags), true)
}

fn validate_expression(
    expr: &Expression,
    tags: Option<&ProjectTags>,
    allow_actions: bool,
) -> Result<(), String> {
    match expr {
        Expression::Action(_) if !allow_actions => {
            return Err("An action cannot be a function argument or an operand of NOT".into());
        }
        Expression::Tag(path)
        | Expression::Action(Action::Set(path) | Action::Reset(path) | Action::Energize(path)) => {
            if let Some(tags) = tags {
                tags.resolve_path(path)?;
            }
        }
        Expression::Series { instructions } => {
            for instruction in instructions {
                validate_expression(instruction, tags, allow_actions)?;
            }
        }
        Expression::Branch { levels } => {
            for level in levels {
                validate_expression(level, tags, allow_actions)?;
            }
        }
        Expression::Not(inner) => validate_expression(inner, tags, false)?,
        Expression::Call { arguments, .. } | Expression::Action(Action::Call { arguments, .. }) => {
            for argument in arguments {
                validate_expression(argument, tags, false)?;
            }
        }
        Expression::Integer(_)
        | Expression::Real(_)
        | Expression::Bool(_)
        | Expression::StringLiteral(_) => {}
    }
    Ok(())
}
