use crate::parser::{Action, ComparisonOperator, Expression, ParsedRung};
use crate::tag::{DataType, ProjectTags, TagPath};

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
    validate_instruction(logic, None)
}

/// Resolve only the paths used by this rung and check their types in context.
pub fn validate_paths(rung: &ParsedRung, tags: &ProjectTags) -> Result<(), String> {
    validate_instruction(&rung.logic, Some(tags))
}

// A rung can mix actions and conditions, even inside a nested series or branch.
fn validate_instruction(expr: &Expression, tags: Option<&ProjectTags>) -> Result<(), String> {
    match expr {
        Expression::Action(Action::Set(path) | Action::Reset(path) | Action::Energize(path)) => {
            if let Some(tags) = tags {
                let ty = scalar_type(path, tags)?;
                if ty != DataType::Bool {
                    return Err(format!("Output '{path}' requires BOOL, found {ty:?}"));
                }
            }
        }
        Expression::Action(Action::Call { arguments, .. }) => validate_arguments(arguments, tags)?,
        Expression::Series { instructions }
        | Expression::Branch {
            levels: instructions,
        } => {
            for instruction in instructions {
                validate_instruction(instruction, tags)?;
            }
        }
        _ => require_bool(expr, tags)?,
    }
    Ok(())
}

fn scalar_type(path: &TagPath, tags: &ProjectTags) -> Result<DataType, String> {
    let resolved = tags.resolve_path(path)?;
    if resolved.array_length.is_some() {
        return Err(format!(
            "Expected a scalar value, but '{path}' is an array. Select an element with an index"
        ));
    }
    DataType::from_str(resolved.data_type).map_err(|error| format!("{error} for '{path}'"))
}

fn require_bool(expr: &Expression, tags: Option<&ProjectTags>) -> Result<(), String> {
    match infer_type(expr, tags)? {
        Some(DataType::Bool) | None => Ok(()),
        Some(ty) => match expr {
            Expression::Tag(path) => Err(format!("Contact '{path}' requires BOOL, found {ty:?}")),
            _ => Err(format!("Expected a BOOL condition, found {ty:?}")),
        },
    }
}

/// Determine the scalar type of a value expression, including nested conditions.
pub fn expression_type(expr: &Expression, tags: &ProjectTags) -> Result<DataType, String> {
    infer_type(expr, Some(tags))?.ok_or_else(|| "Expression has no known scalar type".into())
}

// A partial validation pass can still check subexpressions when a type is unknown.
fn infer_type(expr: &Expression, tags: Option<&ProjectTags>) -> Result<Option<DataType>, String> {
    match expr {
        Expression::Integer(_) => Ok(Some(DataType::Integer)),
        Expression::Real(_) => Ok(Some(DataType::Real)),
        Expression::Bool(_) => Ok(Some(DataType::Bool)),
        Expression::StringLiteral(_) => Ok(Some(DataType::String)),
        Expression::Tag(path) => match tags {
            Some(tags) => Ok(Some(scalar_type(path, tags)?)),
            None => Ok(None),
        },
        Expression::Action(_) => Err("An action cannot be used as a value".into()),
        Expression::Not(inner) => {
            require_bool(inner, tags)?;
            Ok(Some(DataType::Bool))
        }
        Expression::Series { instructions }
        | Expression::Branch {
            levels: instructions,
        } => {
            for instruction in instructions {
                require_bool(instruction, tags)?;
            }
            Ok(Some(DataType::Bool))
        }
        Expression::Comparison {
            left,
            operator,
            right,
        } => {
            validate_comparison(left, operator, right, tags)?;
            Ok(Some(DataType::Bool))
        }
        Expression::Call { arguments, .. } => {
            validate_arguments(arguments, tags)?;
            Ok(None)
        }
    }
}

fn validate_arguments(arguments: &[Expression], tags: Option<&ProjectTags>) -> Result<(), String> {
    for argument in arguments {
        // A tag argument only needs to resolve. It may be a whole UDT or array.
        if let Expression::Tag(path) = argument {
            if let Some(tags) = tags {
                tags.resolve_path(path)?;
            }
        } else {
            infer_type(argument, tags)?;
        }
    }
    Ok(())
}

fn validate_comparison(
    left: &Expression,
    operator: &ComparisonOperator,
    right: &Expression,
    tags: Option<&ProjectTags>,
) -> Result<(), String> {
    // Visit both operands so an unknown type on one side cannot hide an invalid path on the other.
    let left_type = infer_type(left, tags)?;
    let right_type = infer_type(right, tags)?;
    let (Some(left_type), Some(right_type)) = (left_type, right_type) else {
        return Ok(());
    };
    let equality = matches!(
        operator,
        ComparisonOperator::Equal | ComparisonOperator::NotEqual
    );

    if (left_type.is_numeric() && right_type.is_numeric()) || (equality && left_type == right_type)
    {
        return Ok(());
    }

    let describe = |expr: &Expression, ty: DataType| match expr {
        Expression::Tag(path) => format!("'{path}' ({ty:?})"),
        _ => format!("{ty:?}"),
    };
    let rule = if equality {
        "Expected two numbers, two BOOL values or two strings"
    } else {
        "Expected two numbers"
    };
    Err(format!(
        "Cannot compare {} {operator} {}. {rule}",
        describe(left, left_type),
        describe(right, right_type)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;
    use crate::parser::parse;
    use crate::tag::Tag;

    fn test_tags() -> ProjectTags {
        let local = [
            ("Count", "uDiNt"),
            ("Status", "Byte"),
            ("Speed", "lreal"),
            ("Mode", "String"),
            ("Ready", "bool"),
            ("Unrelated", "Motor_UDT"),
        ]
        .into_iter()
        .map(|(name, ty)| Tag {
            name: name.into(),
            data_type: ty.into(),
            length: None,
            comment: None,
            members: vec![],
        })
        .collect();
        ProjectTags {
            local,
            global: vec![],
        }
    }

    #[test]
    fn infer_scalar_values_and_conditions() {
        let tags = test_tags();
        for (expr, ty) in [
            (Expression::Integer("10".into()), DataType::Integer),
            (Expression::Real("1.5".into()), DataType::Real),
            (Expression::StringLiteral("Auto".into()), DataType::String),
            (Expression::Bool(false), DataType::Bool),
            (Expression::Tag("status".parse().unwrap()), DataType::Byte),
            (Expression::Tag("Status.7".parse().unwrap()), DataType::Bool),
        ] {
            assert_eq!(expression_type(&expr, &tags), Ok(ty));
        }
        let rung = parse(lex("IF NOT [Ready OR Count >= 1] THEN Ready").unwrap()).unwrap();
        let Expression::Series { instructions } = &rung.logic else {
            panic!("Expected a series");
        };
        assert_eq!(expression_type(&instructions[0], &tags), Ok(DataType::Bool));
        assert!(expression_type(&instructions[1], &tags).is_err());
    }

    #[test]
    fn numeric_operands_can_mix_widths_and_literal_types() {
        let tags = test_tags();
        for op in ["==", "!=", "<", ">", "<=", ">="] {
            let logic = format!("IF Count {op} Speed AND Status {op} -1.5 THEN Ready");
            let rung = parse(lex(&logic).unwrap()).unwrap();
            validate_paths(&rung, &tags).unwrap();
        }
    }

    #[test]
    fn equality_requires_compatible_values_and_ordering_requires_numbers() {
        let tags = test_tags();
        for logic in [
            "IF Ready == TRUE THEN Ready",
            "IF Mode != 'manual' THEN Ready",
            "IF (Count > 2) == Ready THEN Ready",
        ] {
            let rung = parse(lex(logic).unwrap()).unwrap();
            validate_paths(&rung, &tags).unwrap();
        }
        for logic in [
            "IF Mode == Count THEN Ready",
            "IF Count != FALSE THEN Ready",
            "IF Ready < TRUE THEN Ready",
            "IF Mode >= 'auto' THEN Ready",
            "IF NOT [Ready OR Mode == 1] THEN Ready",
            "IF (Count AND Ready) == TRUE THEN Ready",
        ] {
            let rung = parse(lex(logic).unwrap()).unwrap();
            assert!(validate_paths(&rung, &tags).is_err(), "{logic}");
        }
    }

    #[test]
    fn comparison_errors_identify_both_tags_and_the_operator() {
        let rung = parse(lex("IF Mode >= Count THEN Ready").unwrap()).unwrap();
        let error = validate_paths(&rung, &test_tags()).unwrap_err();
        assert!(
            error.contains("'Mode' (String) >= 'Count' (Integer)"),
            "{error}"
        );
    }

    #[test]
    fn validate_known_values_even_without_a_tag_table() {
        assert!(parse(lex("IF Speed >= 10 THEN Ready").unwrap()).is_ok());
        assert!(parse(lex("IF 1 < 2.5 THEN Ready").unwrap()).is_ok());
        for logic in [
            "IF 'ten' == 10 THEN Ready",
            "IF TRUE > FALSE THEN Ready",
            "IF [A THEN B] == TRUE THEN Ready",
            "IF A == [B THEN C] THEN Ready",
        ] {
            assert!(parse(lex(logic).unwrap()).is_err(), "{logic}");
        }
    }
}
