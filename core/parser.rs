use crate::lexer::{Token, lex};
use crate::tag::{TagPart, TagPath};
use std::str::FromStr;

#[derive(Debug, PartialEq, Eq)]
pub enum Expression {
    Tag(TagPath),

    Integer(String),
    Real(String),
    Bool(bool),
    StringLiteral(String),

    Not(Box<Expression>),

    /// Comparison of 2 'expressions'
    Comparison {
        left: Box<Expression>,
        operator: ComparisonOperator,
        right: Box<Expression>,
    },

    /// Instructions connected in series, in source order.
    Series {
        instructions: Vec<Expression>,
    },

    /// Parallel paths in source order. A level can contain another branch.
    Branch {
        levels: Vec<Expression>,
    },

    Action(Action),

    Call {
        name: String,
        arguments: Vec<Expression>,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Set(TagPath),
    Reset(TagPath),
    Energize(TagPath),
    Call {
        name: String,
        arguments: Vec<Expression>,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum ComparisonOperator {
    Equal,
    NotEqual,
    GreaterThan,
    GreaterOrEqual,
    LessThan,
    LessOrEqual,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ParsedRung {
    pub logic: Expression,
}

// A bare identifier in IF [A, B] is a contact. In THEN [A, B] it is an output.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LevelContext {
    Condition,
    Action,
}

type TokenStream = std::iter::Peekable<std::vec::IntoIter<Token>>;

impl FromStr for TagPath {
    type Err = String;

    fn from_str(input: &str) -> Result<Self, String> {
        let mut stream = lex(input)?.into_iter().peekable();
        let path = parse_target(&mut stream)?;
        match stream.next() {
            None => Ok(path),
            other => Err(expected("the end of the tag path", other)),
        }
    }
}

impl ComparisonOperator {
    fn from_token(token: &Token) -> Option<ComparisonOperator> {
        match token {
            Token::GreaterThan => Some(ComparisonOperator::GreaterThan),
            Token::GreaterOrEqual => Some(ComparisonOperator::GreaterOrEqual),
            Token::LessThan => Some(ComparisonOperator::LessThan),
            Token::LessOrEqual => Some(ComparisonOperator::LessOrEqual),
            Token::EqualTo => Some(ComparisonOperator::Equal),
            Token::NotEqual => Some(ComparisonOperator::NotEqual),
            _ => None,
        }
    }
}

impl std::fmt::Display for ComparisonOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::GreaterThan => ">",
            Self::GreaterOrEqual => ">=",
            Self::LessThan => "<",
            Self::LessOrEqual => "<=",
        })
    }
}

fn expected(description: &str, found: Option<Token>) -> String {
    match found {
        Some(token) => format!("Expected {description}, found '{token}'"),
        None => format!("Expected {description} but reached the end of input"),
    }
}

// The caller has already consumed the base identifier.
fn parse_tag(base: String, stream: &mut TokenStream) -> Result<TagPath, String> {
    let mut path = TagPath {
        base,
        parts: Vec::new(),
    };
    loop {
        match stream.peek() {
            Some(Token::Dot) => {
                stream.next();
                match stream.next() {
                    Some(Token::Ident(name)) => path.parts.push(TagPart::Member(name)),
                    Some(Token::Integer(value)) => {
                        let bit = value
                            .parse::<usize>()
                            .map_err(|_| format!("Invalid bit number '{value}' in '{path}'"))?;
                        path.parts.push(TagPart::Bit(bit));
                        break;
                    }
                    other => {
                        return Err(expected(
                            &format!("a member name or bit number after '{path}.'"),
                            other,
                        ));
                    }
                }
            }
            Some(Token::LeftBracket) => {
                stream.next();
                let index = match stream.next() {
                    Some(Token::Integer(value)) => value
                        .parse::<usize>()
                        .map_err(|_| format!("Invalid array index '{value}' in '{path}'"))?,
                    other => {
                        return Err(expected(
                            &format!("an integer index after '{path}['"),
                            other,
                        ));
                    }
                };
                match stream.next() {
                    Some(Token::RightBracket) => path.parts.push(TagPart::Index(index)),
                    other => return Err(expected(&format!("']' after '{path}[{index}'"), other)),
                }
            }
            _ => break,
        }
    }
    Ok(path)
}

fn parse_target(stream: &mut TokenStream) -> Result<TagPath, String> {
    match stream.next() {
        Some(Token::Ident(name)) => parse_tag(name, stream),
        other => Err(expected("a target tag", other)),
    }
}

fn parse_action(stream: &mut TokenStream) -> Result<Action, String> {
    match stream.next() {
        Some(Token::Set) => Ok(Action::Set(parse_target(stream)?)),
        Some(Token::Reset) => Ok(Action::Reset(parse_target(stream)?)),
        Some(Token::Energize) => Ok(Action::Energize(parse_target(stream)?)),

        Some(Token::Ident(name)) if matches!(stream.peek(), Some(Token::LeftParen)) => {
            let arguments = parse_arguments(&name, stream)?;
            Ok(Action::Call { name, arguments })
        }
        // A bare tag defaults to ENERGIZE.
        Some(Token::Ident(name)) => Ok(Action::Energize(parse_tag(name, stream)?)),
        other => Err(expected(
            "an action, output tag or function block call",
            other,
        )),
    }
}

fn parse_comparison(stream: &mut TokenStream) -> Result<Expression, String> {
    let left = parse_primary(stream)?;
    let Some(operator) = stream.peek().and_then(ComparisonOperator::from_token) else {
        return Ok(left);
    };

    stream.next();
    let right = parse_primary(stream)?;

    Ok(Expression::Comparison {
        left: Box::new(left),
        operator,
        right: Box::new(right),
    })
}

// Calls use the same argument syntax in conditions and actions.
fn parse_arguments(name: &str, stream: &mut TokenStream) -> Result<Vec<Expression>, String> {
    let mut arguments: Vec<Expression> = Vec::new();

    match stream.next() {
        Some(Token::LeftParen) => {}
        other => return Err(expected(&format!("'(' after {name}"), other)),
    }

    if matches!(stream.peek(), Some(Token::RightParen)) {
        stream.next();
        return Ok(arguments);
    }

    loop {
        let position = arguments.len() + 1;
        let argument = parse_expression(stream)
            .map_err(|error| format!("Invalid argument {position} of {name}. {error}"))?;
        arguments.push(argument);

        match stream.next() {
            // Continue so we parse the next expression
            Some(Token::Comma) => continue,

            // End of function
            Some(Token::RightParen) => break,
            None => return Err(format!("Missing ')' to close {name} at the end of input")),
            other => {
                return Err(expected(
                    &format!("',' or ')' after argument {position} of {name}"),
                    other,
                ));
            }
        }
    }
    Ok(arguments)
}

fn parse_primary(stream: &mut TokenStream) -> Result<Expression, String> {
    match stream.next() {
        Some(Token::Ident(name)) => {
            // Left parenthesis signifies start of a function block / AOI
            if matches!(stream.peek(), Some(Token::LeftParen)) {
                let arguments = parse_arguments(&name, stream)?;
                return Ok(Expression::Call { name, arguments });
            }
            let tag = parse_tag(name, stream)?;
            return Ok(Expression::Tag(tag));
        }
        Some(Token::Integer(value)) => Ok(Expression::Integer(value)),

        Some(Token::Real(value)) => Ok(Expression::Real(value)),

        Some(Token::Bool(value)) => Ok(Expression::Bool(value)),

        Some(Token::StringLiteral(value)) => Ok(Expression::StringLiteral(value)),

        Some(Token::LeftParen) => {
            let expr = parse_expression(stream)?;
            match stream.next() {
                Some(Token::RightParen) => Ok(expr),
                other => Err(expected("')' after the expression", other)),
            }
        }

        // Brackets following a tag are handled by parse_tag as array indexes.
        Some(Token::LeftBracket) => parse_brackets(stream, LevelContext::Condition),

        other => Err(expected("an expression", other)),
    }
}

fn parse_not(tokens: &mut TokenStream) -> Result<Expression, String> {
    if matches!(tokens.peek(), Some(Token::Not)) {
        tokens.next();
        Ok(Expression::Not(Box::new(parse_not(tokens)?)))
    } else {
        parse_comparison(tokens)
    }
}

fn parse_and(stream: &mut TokenStream) -> Result<Expression, String> {
    let first = parse_not(stream)?;
    if !matches!(stream.peek(), Some(Token::And)) {
        return Ok(first);
    }

    let mut instructions = vec![first];
    while matches!(stream.peek(), Some(Token::And)) {
        stream.next();
        instructions.push(parse_not(stream)?);
    }

    Ok(Expression::Series { instructions })
}

fn parse_or(stream: &mut TokenStream) -> Result<Expression, String> {
    let first = parse_and(stream)?;
    if !matches!(stream.peek(), Some(Token::Or)) {
        return Ok(first);
    }

    // Each OR at this depth adds a level. A nested branch stays one level.
    let mut levels = vec![first];
    while matches!(stream.peek(), Some(Token::Or)) {
        stream.next();
        levels.push(parse_and(stream)?);
    }

    Ok(Expression::Branch { levels })
}

fn parse_expression(stream: &mut TokenStream) -> Result<Expression, String> {
    parse_or(stream)
}

// The caller consumed '['. Each group owns its closing bracket.
fn parse_brackets(stream: &mut TokenStream, context: LevelContext) -> Result<Expression, String> {
    let group = parse_levels(stream, context)?;
    match stream.next() {
        Some(Token::RightBracket) => Ok(group),
        other => Err(expected("']' after the branch", other)),
    }
}

fn parse_output(stream: &mut TokenStream) -> Result<Expression, String> {
    if matches!(stream.peek(), Some(Token::LeftBracket)) {
        stream.next();
        return parse_brackets(stream, LevelContext::Action);
    }
    Ok(Expression::Action(parse_action(stream)?))
}

fn parse_level(stream: &mut TokenStream, context: LevelContext) -> Result<Expression, String> {
    let mut instructions = Vec::new();

    loop {
        let starts_condition = match stream.peek() {
            Some(Token::If) => {
                stream.next();
                true
            }
            Some(Token::Set | Token::Reset | Token::Energize) => false,
            _ => instructions.is_empty() && context == LevelContext::Condition,
        };

        if starts_condition {
            let condition = parse_expression(stream)?;
            // The enclosing group may supply a shared action, as in IF [A OR B] THEN C.
            let has_then = match stream.peek() {
                Some(Token::Then) => true,
                None | Some(Token::RightBracket | Token::Comma) => false,
                _ if condition.ends_in_action() => false,
                _ => return Err(expected("THEN", stream.next())),
            };

            // Keep the AND chain and the following action in the same series.
            match condition {
                Expression::Series {
                    instructions: inner,
                } => instructions.extend(inner),
                other => instructions.push(other),
            }
            if has_then {
                stream.next();
                instructions.push(parse_output(stream)?);
            }
        } else {
            instructions.push(parse_output(stream)?);
        }

        // Another condition or action continues this level. Commas belong to parse_levels.
        if !matches!(
            stream.peek(),
            Some(Token::If | Token::Set | Token::Reset | Token::Energize | Token::Ident(_))
        ) {
            break;
        }
    }

    if instructions.len() == 1 {
        return Ok(instructions.remove(0));
    }
    Ok(Expression::Series { instructions })
}

fn parse_levels(stream: &mut TokenStream, context: LevelContext) -> Result<Expression, String> {
    let first = parse_level(stream, context)?;
    if !matches!(stream.peek(), Some(Token::Comma)) {
        return Ok(first);
    }

    let mut levels = vec![first];
    while matches!(stream.peek(), Some(Token::Comma)) {
        stream.next();
        levels.push(parse_level(stream, context)?);
    }
    Ok(Expression::Branch { levels })
}

pub fn parse(tokens: Vec<Token>) -> Result<ParsedRung, String> {
    let mut stream = tokens.into_iter().peekable();
    let logic = parse_levels(&mut stream, LevelContext::Action)?;
    match stream.next() {
        None => {
            crate::semantic::validate_logic(&logic)?;
            Ok(ParsedRung { logic })
        }
        other => Err(expected("the end of the rung", other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Build the expected path for simple and dotted names without using the parser.
    fn member_path(name: &str) -> TagPath {
        let mut names = name.split('.');
        TagPath {
            base: names.next().unwrap().to_string(),
            parts: names.map(|s| TagPart::Member(s.to_string())).collect(),
        }
    }

    fn stream_for(input: &str) -> TokenStream {
        crate::lexer::lex(input)
            .expect("test input should tokenize successfully")
            .into_iter()
            .peekable()
    }

    #[test]
    fn test_parse_identifier() {
        let tokens = vec![
            Token::Ident(String::from("Motor")),
            Token::And,
            Token::Ident(String::from("Running")),
        ];

        let mut stream = tokens.into_iter().peekable();

        let expression = parse_primary(&mut stream);

        assert_eq!(expression, Ok(Expression::Tag(member_path("Motor"))));

        // Make sure we only consumed one token
        assert_eq!(stream.next(), Some(Token::And));
    }

    #[test]
    fn test_parse_not() {
        let tokens = vec![Token::Not, Token::Ident(String::from("Running"))];
        let mut stream = tokens.into_iter().peekable();
        let expression = parse_not(&mut stream);

        assert_eq!(expression.unwrap(), Expression::Not(boxed_tag("Running")))
    }

    #[test]
    fn test_nested_not() {
        let tokens = vec![
            Token::Not,
            Token::Not,
            Token::Ident(String::from("Running")),
        ];
        let mut stream = tokens.into_iter().peekable();
        let expression = parse_not(&mut stream);

        assert_eq!(
            expression.unwrap(),
            Expression::Not(Box::new(Expression::Not(boxed_tag("Running"))))
        )
    }

    #[test]
    fn test_not_leaves_and_unconsumed() {
        let tokens = vec![
            Token::Not,
            Token::Ident(String::from("Running")),
            Token::And,
            Token::Ident(String::from("Faulted")),
        ];
        let mut stream = tokens.into_iter().peekable();
        let expression = parse_not(&mut stream);

        assert_eq!(expression.unwrap(), Expression::Not(boxed_tag("Running")));

        assert_eq!(stream.next(), Some(Token::And));
    }

    #[test]
    fn test_parse_and_with_one_operand() {
        let mut stream = stream_for("TRUE");

        assert_eq!(parse_and(&mut stream), Ok(Expression::Bool(true)));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_and_creates_one_series_in_source_order() {
        let mut stream = stream_for("A AND B AND C");
        let expected = Expression::Series {
            instructions: vec![tag("A"), tag("B"), tag("C")],
        };

        assert_eq!(parse_and(&mut stream), Ok(expected));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_parentheses_preserve_a_nested_series() {
        let mut stream = stream_for("A AND (B AND C)");
        let inner = Expression::Series {
            instructions: vec![tag("B"), tag("C")],
        };
        let expected = Expression::Series {
            instructions: vec![tag("A"), inner],
        };

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_not_binds_more_tightly_than_and() {
        let mut stream = stream_for("NOT Faulted AND NOT Stopped");
        let not_faulted = Expression::Not(boxed_tag("Faulted"));
        let not_stopped = Expression::Not(boxed_tag("Stopped"));

        let expected = Expression::Series {
            instructions: vec![not_faulted, not_stopped],
        };
        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_parse_and_leaves_or_and_then_for_the_caller() {
        for (input, next) in [("A AND B OR C", Token::Or), ("A AND B THEN C", Token::Then)] {
            let mut stream = stream_for(input);
            let expected = Expression::Series {
                instructions: vec![tag("A"), tag("B")],
            };

            assert_eq!(parse_and(&mut stream), Ok(expected), "{input}");
            assert_eq!(stream.next(), Some(next), "{input}");
            assert_eq!(stream.next(), Some(Token::Ident("C".into())), "{input}");
        }
    }

    #[test]
    fn test_parse_not_rejects_missing_operand() {
        for input in ["NOT", "NOT AND", "NOT NOT THEN"] {
            let mut stream = stream_for(input);
            assert!(
                parse_not(&mut stream).is_err(),
                "expected {input:?} to fail"
            );
        }
    }

    #[test]
    fn test_parse_and_rejects_missing_operands() {
        for input in [
            "",
            "AND A",
            "A AND",
            "A AND AND B",
            "A AND NOT",
            "A AND THEN B",
        ] {
            let mut stream = stream_for(input);
            assert!(
                parse_and(&mut stream).is_err(),
                "expected {input:?} to fail"
            );
        }
    }

    #[test]
    fn test_parse_or_basic() {
        let mut stream = stream_for("A AND B OR C");
        let left = Expression::Series {
            instructions: vec![tag("A"), tag("B")],
        };
        let expected = Expression::Branch {
            levels: vec![left, tag("C")],
        };

        assert_eq!(parse_or(&mut stream).unwrap(), expected)
    }

    fn tag(name: &str) -> Expression {
        Expression::Tag(member_path(name))
    }

    fn energize(name: &str) -> Expression {
        Expression::Action(Action::Energize(member_path(name)))
    }

    fn series(instructions: Vec<Expression>) -> Expression {
        Expression::Series { instructions }
    }

    fn branch(levels: Vec<Expression>) -> Expression {
        Expression::Branch { levels }
    }

    fn boxed_tag(name: &str) -> Box<Expression> {
        Box::new(tag(name))
    }

    #[test]
    fn test_and_binds_more_tightly_than_or() {
        let mut stream = stream_for("A OR B AND C");
        let right = Expression::Series {
            instructions: vec![tag("B"), tag("C")],
        };
        let expected = Expression::Branch {
            levels: vec![tag("A"), right],
        };

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_not_and_or_precedence() {
        let mut stream = stream_for("NOT A AND B OR C AND NOT D");
        let not_a = Expression::Not(boxed_tag("A"));
        let not_d = Expression::Not(boxed_tag("D"));
        let left = Expression::Series {
            instructions: vec![not_a, tag("B")],
        };
        let right = Expression::Series {
            instructions: vec![tag("C"), not_d],
        };
        let expected = Expression::Branch {
            levels: vec![left, right],
        };

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_or_creates_one_branch_with_three_levels() {
        let expected = Expression::Branch {
            levels: vec![tag("A"), tag("B"), tag("C")],
        };

        for input in ["A OR B OR C", "[A OR B OR C]"] {
            let mut stream = stream_for(input);
            assert_eq!(parse_expression(&mut stream).unwrap(), expected, "{input}");
            assert_eq!(stream.next(), None);
        }
    }

    #[test]
    fn test_brackets_preserve_nested_levels_on_either_side() {
        let left = Expression::Branch {
            levels: vec![tag("A"), tag("B")],
        };
        let right = Expression::Branch {
            levels: vec![tag("C"), tag("D")],
        };
        let expected = Expression::Branch {
            levels: vec![left, right],
        };
        let mut stream = stream_for("[A OR B] OR [C OR D] THEN Run");

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), Some(Token::Then));
    }

    #[test]
    fn test_nested_branch_with_array_index_and_series_contact() {
        let tokens = lex("IF [A OR Ready[0] AND [B OR C]] THEN Run").unwrap();
        let ready = Expression::Tag(TagPath {
            base: "Ready".into(),
            parts: vec![TagPart::Index(0)],
        });
        let inner = Expression::Branch {
            levels: vec![tag("B"), tag("C")],
        };
        let second_level = Expression::Series {
            instructions: vec![ready, inner],
        };
        let expected = ParsedRung {
            logic: series(vec![branch(vec![tag("A"), second_level]), energize("Run")]),
        };

        assert_eq!(parse(tokens), Ok(expected));
    }

    #[test]
    fn test_rejects_malformed_branches() {
        for input in ["[]", "[A OR ]", "[A OR B", "[A OR B)", "[A OR [B OR C]"] {
            let mut stream = stream_for(input);
            assert!(parse_expression(&mut stream).is_err(), "{input}");
        }
    }

    #[test]
    fn test_mixed_expression_stops_before_then() {
        let mut stream = stream_for("A OR NOT B AND C OR D THEN Running");
        let not_b = Expression::Not(boxed_tag("B"));
        let middle = Expression::Series {
            instructions: vec![not_b, tag("C")],
        };
        let expected = Expression::Branch {
            levels: vec![tag("A"), middle, tag("D")],
        };

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), Some(Token::Then));
        assert_eq!(stream.next(), Some(Token::Ident("Running".into())));
    }

    #[test]
    fn test_parentheses_override_and_precedence() {
        let mut stream = stream_for("(A OR B) AND C");
        let group = Expression::Branch {
            levels: vec![tag("A"), tag("B")],
        };
        let expected = Expression::Series {
            instructions: vec![group, tag("C")],
        };

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_not_applies_to_the_whole_group() {
        let mut stream = stream_for("NOT (A OR B)");
        let group = Expression::Branch {
            levels: vec![tag("A"), tag("B")],
        };
        let expected = Expression::Not(Box::new(group));

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_nested_parentheses_stop_before_then() {
        let mut stream = stream_for("((A OR B) AND (C OR D)) THEN Running");
        let left = Expression::Branch {
            levels: vec![tag("A"), tag("B")],
        };
        let right = Expression::Branch {
            levels: vec![tag("C"), tag("D")],
        };
        let expected = Expression::Series {
            instructions: vec![left, right],
        };

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), Some(Token::Then));
        assert_eq!(stream.next(), Some(Token::Ident("Running".into())));
    }

    #[test]
    fn test_missing_closing_parenthesis_returns_error() {
        for input in ["(A OR B", "((A)", "(A AND B THEN Running"] {
            let mut stream = stream_for(input);
            assert!(
                parse_expression(&mut stream).is_err(),
                "expected {input:?} to fail"
            );
        }
    }

    #[test]
    fn test_rejects_closing_parenthesis_where_an_operand_is_expected() {
        for input in [")", "()", "(())", "(A AND )", "NOT ()"] {
            let mut stream = stream_for(input);
            assert!(
                parse_expression(&mut stream).is_err(),
                "expected {input:?} to fail"
            );
        }
    }

    // --- TAG PARSING ---
    #[test]
    fn test_parse_path_with_nested_arrays_and_bit() {
        let input = "Lines[1].Stations[2].Motors[3].Faults[0].15";
        let path = input.parse::<TagPath>().unwrap();
        assert_eq!(path.base, "Lines");
        assert_eq!(
            path.parts,
            vec![
                TagPart::Index(1),
                TagPart::Member("Stations".into()),
                TagPart::Index(2),
                TagPart::Member("Motors".into()),
                TagPart::Index(3),
                TagPart::Member("Faults".into()),
                TagPart::Index(0),
                TagPart::Bit(15),
            ]
        );
        assert_eq!(path.to_string(), input);
    }

    #[test]
    fn test_parse_rung_with_bits_on_both_sides() {
        let tokens = lex("IF MyDint.0 THEN SET MyDintArray[0].31").unwrap();
        let expected = ParsedRung {
            logic: series(vec![
                Expression::Tag(TagPath {
                    base: "MyDint".into(),
                    parts: vec![TagPart::Bit(0)],
                }),
                Expression::Action(Action::Set(TagPath {
                    base: "MyDintArray".into(),
                    parts: vec![TagPart::Index(0), TagPart::Bit(31)],
                })),
            ]),
        };
        assert_eq!(parse(tokens), Ok(expected));
    }

    #[test]
    fn test_rejects_malformed_paths() {
        for input in [
            "Faults[]",
            "Faults[",
            "Faults[1",
            "Faults[1,2]",
            "Faults[-1]",
            "Faults[1.5]",
            "Faults[i]",
            "Faults[1].",
            "Faults[1].0.1",
            "Faults.0.More",
            "Faults.0[1]",
            "Faults[0] Extra",
        ] {
            assert!(
                input.parse::<TagPath>().is_err(),
                "expected {input} to fail"
            );
        }
    }

    #[test]
    fn test_tag_parse_simple_tag() {
        let mut stream = stream_for("START_PB");
        let tag_name = String::from("START_PB");

        // Parser consumers first ident
        stream.next();
        let result = parse_tag(tag_name, &mut stream);

        assert_eq!(result.unwrap(), member_path("START_PB"));
    }

    #[test]
    fn test_tag_parse_nested_udt() {
        let mut stream = stream_for("Motor.Status.Running");
        let tag_name = String::from("Motor");

        // Parse consumes first ident
        stream.next();
        let result = parse_tag(tag_name, &mut stream);

        assert_eq!(result.unwrap(), member_path("Motor.Status.Running"));
    }

    #[test]
    fn test_tag_parse_rejects_dbl_dot() {
        let mut stream = stream_for("Motor..Running");

        // Parse consumes first ident
        stream.next();
        let tag_name = String::from("Motor");
        let result = parse_tag(tag_name, &mut stream);
        assert!(result.is_err())
    }

    #[test]
    fn test_tag_parse_consumes_tag_only() {
        let mut stream = stream_for("Motor.Status.Running AND Debug");
        let tag_name = String::from("Motor");

        // Parse consumes first ident
        stream.next();
        let _ = parse_tag(tag_name, &mut stream);
        assert_eq!(stream.next(), Some(Token::And));
    }

    // --- TARGET PARSING ---

    #[test]
    fn test_parse_target() {
        for input in ["Running", "Motor.Running", "Motor.Status.Running"] {
            let mut stream = stream_for(input);
            assert_eq!(parse_target(&mut stream), Ok(member_path(input)));
            assert_eq!(stream.next(), None);
        }
    }

    #[test]
    fn test_parse_target_leaves_next_token() {
        let mut stream = stream_for("Motor.Running AND Debug");
        assert_eq!(parse_target(&mut stream), Ok(member_path("Motor.Running")));
        assert_eq!(stream.next(), Some(Token::And));
    }

    #[test]
    fn test_parse_target_requires_an_identifier() {
        for input in ["", "100", "TRUE", "AND"] {
            let mut stream = stream_for(input);
            assert!(
                parse_target(&mut stream).is_err(),
                "expected {input:?} to fail"
            );
        }
    }

    #[test]
    fn test_parse_target_rejects_missing_member() {
        let mut stream = stream_for("Motor.");
        assert_eq!(
            parse_target(&mut stream),
            Err(String::from(
                "Expected a member name or bit number after 'Motor.' but reached the end of input"
            ))
        );
    }

    // --- ACTION PARSING ---

    #[test]
    fn test_parse_action_with_keyword() {
        for (input, expected) in [
            ("SET Running", Action::Set(member_path("Running"))),
            (
                "RESET Motor.Faulted",
                Action::Reset(member_path("Motor.Faulted")),
            ),
            (
                "ENERGIZE Motor.Status.Ready",
                Action::Energize(member_path("Motor.Status.Ready")),
            ),
        ] {
            let mut stream = stream_for(input);
            assert_eq!(parse_action(&mut stream), Ok(expected), "{input}");
            assert_eq!(stream.next(), None);
        }
    }

    #[test]
    fn test_parse_action_defaults_to_energize() {
        for input in ["Running", "Motor.Running"] {
            let mut stream = stream_for(input);
            assert_eq!(
                parse_action(&mut stream),
                Ok(Action::Energize(member_path(input)))
            );
            assert_eq!(stream.next(), None);
        }
    }

    #[test]
    fn test_parse_action_leaves_trailing_tokens_for_caller() {
        let mut stream = stream_for("SET Running AND Debug");
        assert_eq!(
            parse_action(&mut stream),
            Ok(Action::Set(member_path("Running")))
        );
        assert_eq!(stream.next(), Some(Token::And));
    }

    #[test]
    fn test_parse_action_rejects_invalid_actions_and_targets() {
        for input in [
            "",
            "AND Running",
            "SET",
            "RESET 100",
            "ENERGIZE TRUE",
            "SET Motor.",
            "Motor..Running",
        ] {
            let mut stream = stream_for(input);
            assert!(
                parse_action(&mut stream).is_err(),
                "expected {input:?} to fail"
            );
        }
    }

    // --- FUNCTION BLOCK PARSING ---

    #[test]
    fn test_single_fb() {
        let mut stream = stream_for("FESTO_SERVO(Inputs, Drive, Outputs)");
        let result = parse_primary(&mut stream);
        let expected = Expression::Call {
            name: String::from("FESTO_SERVO"),
            arguments: vec![
                Expression::Tag(member_path("Inputs")),
                Expression::Tag(member_path("Drive")),
                Expression::Tag(member_path("Outputs")),
            ],
        };

        assert_eq!(result, Ok(expected));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_call_preserves_argument_types_and_order() {
        let mut stream = stream_for("MotorFB(Motor.Speed, 100, 3.14, TRUE, 'Auto, slow')");
        let expected = Expression::Call {
            name: "MotorFB".into(),
            arguments: vec![
                Expression::Tag(member_path("Motor.Speed")),
                Expression::Integer("100".into()),
                Expression::Real("3.14".into()),
                Expression::Bool(true),
                Expression::StringLiteral("Auto, slow".into()),
            ],
        };

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_nested_call_is_one_argument() {
        let mut stream = stream_for("EQU(MAX(Motor.Speed, Backup.Speed), 20)");
        let max = Expression::Call {
            name: "MAX".into(),
            arguments: vec![
                Expression::Tag(member_path("Motor.Speed")),
                Expression::Tag(member_path("Backup.Speed")),
            ],
        };
        let expected = Expression::Call {
            name: "EQU".into(),
            arguments: vec![max, Expression::Integer("20".into())],
        };

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_call_parses_logical_expressions_as_arguments() {
        let mut stream = stream_for("Check(Start OR Jog AND Ready, NOT Faulted)");
        let jog_and_ready = Expression::Series {
            instructions: vec![tag("Jog"), tag("Ready")],
        };
        let expected = Expression::Call {
            name: "Check".into(),
            arguments: vec![
                Expression::Branch {
                    levels: vec![tag("Start"), jog_and_ready],
                },
                Expression::Not(boxed_tag("Faulted")),
            ],
        };

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn test_call_in_condition_stops_before_then() {
        let mut stream = stream_for("NOT EQU(Speed, 0) AND Ready THEN Running");
        let equ = Expression::Call {
            name: "EQU".into(),
            arguments: vec![
                Expression::Tag(member_path("Speed")),
                Expression::Integer("0".into()),
            ],
        };
        let not_equ = Expression::Not(Box::new(equ));
        let expected = Expression::Series {
            instructions: vec![not_equ, tag("Ready")],
        };

        assert_eq!(parse_expression(&mut stream), Ok(expected));
        assert_eq!(stream.next(), Some(Token::Then));
        assert_eq!(stream.next(), Some(Token::Ident("Running".into())));
    }

    #[test]
    fn test_call_rejects_malformed_arguments_and_delimiters() {
        for input in [
            "EQU(, B)",
            "EQU(A, )",
            "EQU(A,, B)",
            "EQU(A B)",
            "EQU(A, B",
            "EQU(A AND, B)",
            "EQU(Motor..Speed, 20)",
            "EQU(MAX(A, B), 20",
            "EQU(MAX(A, ), 20)",
        ] {
            let mut stream = stream_for(input);
            let result = parse_expression(&mut stream);
            assert!(
                result.is_err(),
                "expected {input:?} to fail, got {result:?}"
            );
        }
    }

    #[test]
    fn test_call_distinguishes_missing_separator_from_missing_close() {
        for (input, message) in [
            (
                "EQU(A B)",
                "Expected ',' or ')' after argument 1 of EQU, found 'B'",
            ),
            ("EQU(A, B", "Missing ')' to close EQU at the end of input"),
            (
                "EQU(A, B THEN Run",
                "Expected ',' or ')' after argument 2 of EQU, found 'THEN'",
            ),
        ] {
            let mut stream = stream_for(input);
            assert_eq!(
                parse_expression(&mut stream),
                Err(message.into()),
                "{input}"
            );
        }
    }

    #[test]
    fn test_call_reports_which_argument_failed() {
        for (input, message) in [
            (
                "EQU(A, )",
                "Invalid argument 2 of EQU. Expected an expression, found ')'",
            ),
            (
                "EQU(A,",
                "Invalid argument 2 of EQU. Expected an expression but reached the end of input",
            ),
            (
                "EQU(Motor..Speed, 20)",
                "Invalid argument 1 of EQU. Expected a member name or bit number after 'Motor.', found '.'",
            ),
            (
                "EQU(MAX(A, ), 20)",
                "Invalid argument 1 of EQU. Invalid argument 2 of MAX. Expected an expression, found ')'",
            ),
        ] {
            let mut stream = stream_for(input);
            assert_eq!(
                parse_expression(&mut stream),
                Err(message.into()),
                "{input}"
            );
        }
    }

    #[test]
    fn test_call_no_arguments() {
        let mut stream = stream_for("Ready()");
        assert_eq!(
            parse_expression(&mut stream).unwrap(),
            Expression::Call {
                name: String::from("Ready"),
                arguments: vec![]
            }
        );
    }

    // --- TEST FULL RUNG ---
    #[test]
    fn test_unconditional_actions() {
        for (input, action) in [
            ("Run", Action::Energize(member_path("Run"))),
            ("ENERGIZE Run", Action::Energize(member_path("Run"))),
            ("SET Run", Action::Set(member_path("Run"))),
            ("RESET Run", Action::Reset(member_path("Run"))),
            (
                "Tick()",
                Action::Call {
                    name: "Tick".into(),
                    arguments: vec![],
                },
            ),
        ] {
            let rung = parse(lex(input).unwrap()).unwrap();
            assert_eq!(rung.logic, Expression::Action(action), "{input}");
        }
    }

    #[test]
    fn test_multiple_actions_stay_in_order_on_one_level() {
        let rung = parse(lex("IF A THEN B IF C THEN Z").unwrap()).unwrap();
        assert_eq!(
            rung.logic,
            series(vec![tag("A"), energize("B"), tag("C"), energize("Z")])
        );

        let rung = parse(lex("RESET B IF C THEN SET Z").unwrap()).unwrap();
        assert_eq!(
            rung.logic,
            series(vec![
                Expression::Action(Action::Reset(member_path("B"))),
                tag("C"),
                Expression::Action(Action::Set(member_path("Z"))),
            ])
        );
    }

    #[test]
    fn test_parallel_levels_can_each_end_in_a_different_action() {
        let tokens = lex("[IF A THEN B], IF [C THEN D], IF [X OR Y THEN FB_CALL(Z)]").unwrap();
        let call = Expression::Action(Action::Call {
            name: "FB_CALL".into(),
            arguments: vec![tag("Z")],
        });
        let expected = branch(vec![
            series(vec![tag("A"), energize("B")]),
            series(vec![tag("C"), energize("D")]),
            series(vec![branch(vec![tag("X"), tag("Y")]), call]),
        ]);

        assert_eq!(parse(tokens).unwrap().logic, expected);
    }

    #[test]
    fn test_contacts_share_outputs_and_nested_levels_keep_their_own_actions() {
        let tokens = lex("IF [A, B] THEN [C, [IF D THEN X, Y]]").unwrap();
        let contacts = branch(vec![tag("A"), tag("B")]);
        let nested = branch(vec![series(vec![tag("D"), energize("X")]), energize("Y")]);
        let outputs = branch(vec![energize("C"), nested]);

        assert_eq!(
            parse(tokens).unwrap().logic,
            series(vec![contacts, outputs])
        );
    }

    #[test]
    fn test_actions_inside_a_branch_can_rejoin_a_series() {
        let tokens = lex("IF X AND [A THEN B, C THEN D] AND Y THEN Z").unwrap();
        let middle = branch(vec![
            series(vec![tag("A"), energize("B")]),
            series(vec![tag("C"), energize("D")]),
        ]);
        let expected = series(vec![tag("X"), middle, tag("Y"), energize("Z")]);

        assert_eq!(parse(tokens).unwrap().logic, expected);
    }

    #[test]
    fn test_commas_in_calls_are_not_parallel_levels() {
        let tokens = lex("IF Check(A, B) THEN [FB_CALL(C, Read(X, Y)), D]").unwrap();
        let condition = Expression::Call {
            name: "Check".into(),
            arguments: vec![tag("A"), tag("B")],
        };
        let read = Expression::Call {
            name: "Read".into(),
            arguments: vec![tag("X"), tag("Y")],
        };
        let output = Expression::Action(Action::Call {
            name: "FB_CALL".into(),
            arguments: vec![tag("C"), read],
        });

        assert_eq!(
            parse(tokens).unwrap().logic,
            series(vec![condition, branch(vec![output, energize("D")]),])
        );
    }

    #[test]
    fn test_every_terminal_path_requires_an_action() {
        for input in [
            "IF A THEN B IF C",
            "[IF A THEN B, IF C]",
            "IF [A THEN B, C OR D]",
            "IF A THEN [B, [C, IF D]]",
            "IF A THEN [IF B, IF C THEN D]",
        ] {
            let error = parse(lex(input).unwrap()).unwrap_err();
            assert!(error.contains("action"), "{input} failed with {error}");
        }
    }

    #[test]
    fn test_actions_cannot_be_values() {
        for input in [
            "IF NOT [A THEN B] THEN C",
            "IF Check([A THEN B]) THEN C",
            "FB_CALL(A, [X THEN Y])",
        ] {
            let error = parse(lex(input).unwrap()).unwrap_err();
            assert!(error.contains("action"), "{input} failed with {error}");
        }
    }

    #[test]
    fn test_parse_simple_rung() {
        let tokens = crate::lexer::lex("IF Start THEN Running").unwrap();

        let result = parse(tokens);

        let expected = ParsedRung {
            logic: series(vec![tag("Start"), energize("Running")]),
        };

        assert_eq!(result, Ok(expected));
    }

    #[test]
    fn test_parse_rung_with_a_branch_in_the_middle_of_a_series() {
        let tokens = lex("IF A AND B AND [C OR D AND E] AND NOT F THEN Running").unwrap();
        let second_level = Expression::Series {
            instructions: vec![tag("D"), tag("E")],
        };
        let branch = Expression::Branch {
            levels: vec![tag("C"), second_level],
        };
        let expected = ParsedRung {
            logic: series(vec![
                tag("A"),
                tag("B"),
                branch,
                Expression::Not(boxed_tag("F")),
                energize("Running"),
            ]),
        };

        assert_eq!(parse(tokens), Ok(expected));
    }

    #[test]
    fn test_parse_rung_with_grouped_condition_and_set() {
        let tokens =
            crate::lexer::lex("IF (Start OR Motor.Running) AND NOT Stop THEN SET Motor.Running")
                .unwrap();
        let start_or_running = Expression::Branch {
            levels: vec![tag("Start"), tag("Motor.Running")],
        };
        let not_stop = Expression::Not(boxed_tag("Stop"));
        let expected = ParsedRung {
            logic: series(vec![
                start_or_running,
                not_stop,
                Expression::Action(Action::Set(member_path("Motor.Running"))),
            ]),
        };

        assert_eq!(parse(tokens), Ok(expected));
    }

    #[test]
    fn test_parse_rung_with_call_and_reset() {
        let tokens = crate::lexer::lex("IF EQU(Motor.Speed, 0) THEN RESET Motor.Running").unwrap();
        let expected = ParsedRung {
            logic: series(vec![
                Expression::Call {
                    name: "EQU".into(),
                    arguments: vec![tag("Motor.Speed"), Expression::Integer("0".into())],
                },
                Expression::Action(Action::Reset(member_path("Motor.Running"))),
            ]),
        };

        assert_eq!(parse(tokens), Ok(expected));
    }

    #[test]
    fn test_parse_rung_with_explicit_energize() {
        let tokens =
            crate::lexer::lex("if Start or Jog and Ready then energize Motor.Running").unwrap();
        let jog_and_ready = Expression::Series {
            instructions: vec![tag("Jog"), tag("Ready")],
        };
        let expected = ParsedRung {
            logic: series(vec![
                branch(vec![tag("Start"), jog_and_ready]),
                energize("Motor.Running"),
            ]),
        };

        assert_eq!(parse(tokens), Ok(expected));
    }

    #[test]
    fn test_parse_rung_requires_a_complete_condition_and_action() {
        for (input, message) in [
            (
                "Start THEN Running",
                "Expected the end of the rung, found 'THEN'",
            ),
            (
                "IF Start",
                "Expected THEN and an action at the end of every rung path",
            ),
            ("IF Start SET Running", "Expected THEN, found 'SET'"),
        ] {
            let tokens = crate::lexer::lex(input).unwrap();
            assert_eq!(parse(tokens), Err(message.into()), "{input}");
        }
    }

    #[test]
    fn test_parse_rung_rejects_invalid_conditions_and_actions() {
        for input in [
            "",
            "[]",
            "THEN Running",
            ", Running",
            "[IF A THEN B,]",
            "IF A THEN B,, SET C",
            "IF A THEN [B, C",
            "IF A THEN B IF THEN C",
            "IF A THEN B THEN C",
            "IF A THEN FB_CALL(B, )",
            "IF THEN Running",
            "IF Start AND THEN Running",
            "IF (Start OR Jog THEN Running",
            "IF Start) THEN Running",
            "IF EQU(Speed, ) THEN Running",
            "IF Start THEN",
            "IF Start THEN SET",
            "IF Start THEN RESET 100",
            "IF Start THEN Motor.",
        ] {
            let tokens = crate::lexer::lex(input).unwrap();
            let result = parse(tokens);
            assert!(
                result.is_err(),
                "expected {input:?} to fail, got {result:?}"
            );
        }
    }

    #[test]
    fn test_parse_rung_rejects_trailing_tokens() {
        let tokens = crate::lexer::lex("IF Start THEN SET Running AND Debug").unwrap();
        let result = parse(tokens);
        assert!(
            result.is_err(),
            "expected an error for 'AND Debug', got {result:?}"
        );
    }
}
