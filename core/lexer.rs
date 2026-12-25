use std::fmt::{self};

#[derive(Debug, PartialEq, Eq)]
pub enum Token {
    // Keywords
    If,
    Then,
    Set,
    Reset,
    Energize,

    // Logical operators
    And,
    Or,
    Not,
    GreaterOrEqual,
    GreaterThan,
    LessThan,
    LessOrEqual,
    EqualTo,
    NotEqual,

    // Punctuation
    LeftParen,
    RightParen,
    LeftBracket,
    RightBracket,
    Dot,
    Comma,
    Assign,

    // Identifiers
    Ident(String),

    // Literals
    Integer(String),
    Real(String),
    Bool(bool),
    StringLiteral(String),
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Token::Ident(value) | Token::Integer(value) | Token::Real(value) => f.write_str(value),
            Token::StringLiteral(value) => write!(f, "{value:?}"),
            Token::Bool(true) => f.write_str("TRUE"),
            Token::Bool(false) => f.write_str("FALSE"),
            Token::If => f.write_str("IF"),
            Token::Then => f.write_str("THEN"),
            Token::Set => f.write_str("SET"),
            Token::Reset => f.write_str("RESET"),
            Token::Energize => f.write_str("ENERGIZE"),
            Token::And => f.write_str("AND"),
            Token::Or => f.write_str("OR"),
            Token::Not => f.write_str("NOT"),
            Token::LeftParen => f.write_str("("),
            Token::RightParen => f.write_str(")"),
            Token::LeftBracket => f.write_str("["),
            Token::RightBracket => f.write_str("]"),
            Token::Dot => f.write_str("."),
            Token::Comma => f.write_str(","),
            Token::GreaterOrEqual => f.write_str(">="),
            Token::GreaterThan => f.write_str(">"),
            Token::LessOrEqual => f.write_str("<="),
            Token::LessThan => f.write_str("<"),
            Token::EqualTo => f.write_str("=="),
            Token::Assign => f.write_str("="),
            Token::NotEqual => f.write_str("!="),
        }
    }
}

fn classify_number(word: String) -> Result<Token, String> {
    let trimmed = word.trim();

    // Any integer or decimal (also accepts scientific notation like "1e5")
    let is_any_number = trimmed.parse::<f64>().is_ok_and(f64::is_finite);
    if !is_any_number {
        return Err(String::from(
            "Invalid number! Ensure number is valid and not infinite",
        ));
    }

    // Signed integer only (rejects decimals)
    let is_int = trimmed.parse::<i64>().is_ok();
    if is_int {
        return Ok(Token::Integer(trimmed.to_string()));
    } else {
        return Ok(Token::Real(trimmed.to_string()));
    }
}

/// Note that classify does not do it for string literals. These are found in the lex fn itself
fn classify(word: String) -> Token {
    let upper_word = word.to_ascii_uppercase();
    let str_word = upper_word.as_str();

    match str_word {
        "IF" => Token::If,
        "THEN" => Token::Then,
        "AND" => Token::And,
        "OR" => Token::Or,
        "NOT" => Token::Not,
        "SET" => Token::Set,
        "RESET" => Token::Reset,
        "ENERGIZE" => Token::Energize,

        "TRUE" => Token::Bool(true),
        "FALSE" => Token::Bool(false),

        "(" => Token::LeftParen,
        ")" => Token::RightParen,
        "[" => Token::LeftBracket,
        "]" => Token::RightBracket,
        "," => Token::Comma,
        "." => Token::Dot,

        ">" => Token::GreaterThan,
        ">=" => Token::GreaterOrEqual,
        "<" => Token::LessThan,
        "<=" => Token::LessOrEqual,
        "==" => Token::EqualTo,
        "!=" => Token::NotEqual,
        "=" => Token::Assign,

        // Identifiers are not uppercase, so use original word
        _ => Token::Ident(word),
    }
}

fn belongs_to_token(c: char) -> bool {
    return c.is_ascii_alphanumeric() || c == '_';
}

pub fn lex(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = input.char_indices().peekable();

    while let Some((offset, c)) = chars.next() {
        match c {
            //
            // Whitespace
            c if c.is_ascii_whitespace() => continue,

            // string literal, @ sybol assigns delimiter to whichever matches
            delimiter @ ('"' | '\'') => {
                let mut word = String::new();

                loop {
                    match chars.next() {
                        Some((_, next)) if next == delimiter => break,
                        Some((_, next)) => word.push(next),
                        None => {
                            return Err(format!("Unterminated string literal at byte {offset}"));
                        }
                    }
                }
                tokens.push(Token::StringLiteral(word));
            }

            // Beginning of a typical token (not string literal)
            c if belongs_to_token(c) || c == '-' => {
                let mut word = String::from(c);
                let mut has_sign = c == '-';
                let mut is_number = c.is_ascii_digit() || has_sign;
                while let Some((_, next)) = chars.peek().copied() {
                    // An exponent can have its own sign. Tags like 1Engine are still valid.
                    if is_number && matches!(next, 'e' | 'E') {
                        word.push(next);
                        chars.next();
                        if let Some((_, sign)) = chars.next_if(|&(_, ch)| matches!(ch, '+' | '-')) {
                            word.push(sign);
                            has_sign = true;
                        }
                        is_number = matches!(chars.peek(), Some((_, '0'..='9')));
                        continue;
                    }

                    // If next is not a part of a token, finalize the word and break
                    if !belongs_to_token(next) {
                        // A number after a tag's dot selects a bit. Another dot ends it.
                        if is_number && next == '.' && !matches!(tokens.last(), Some(Token::Dot)) {
                            word.push(next);
                            chars.next();
                            continue;
                        }
                        break;
                    }

                    // Check if this is a literal number, or if this was just a tag that starts with a number
                    // Tags that start with a number is only allowed in siemens, but we just allow it here
                    // for now no matter what
                    if is_number && !next.is_ascii_digit() && next != '.' {
                        is_number = false;
                    }

                    word.push(next);
                    chars.next();
                }
                // A signed value cannot fall back to being a tag name.
                if is_number || has_sign {
                    tokens.push(classify_number(word)?)
                } else {
                    tokens.push(classify(word));
                }
            }

            // Punctuation
            '(' | ')' | '[' | ']' | ',' | '.' => {
                tokens.push(classify(String::from(c)));
            }

            // Comparison
            '<' | '>' | '=' | '!' => {
                let mut word = String::from(c);

                if matches!(chars.peek(), Some((_, '='))) {
                    chars.next();
                    word.push('=');
                } else if c == '!' {
                    return Err(format!("Expected '=' after '!' at byte {offset}"));
                }
                tokens.push(classify(word));
            }

            // Unknown
            _ => {
                return Err(format!(
                    "Invalid character in '{input}' at location {offset}! {c}",
                ));
            }
        }
    }

    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    // TOKEN TESTS

    /// Test that a keyword always matches regardless of case
    fn test_keyword_case_insensitive(word: &str, token: Token) {
        // First assert that the initial token works (all upper and all lower)
        let test_word = String::from(word);
        assert_eq!(classify(test_word.to_ascii_uppercase()), token);
        assert_eq!(classify(test_word.to_ascii_lowercase()), token);

        // Turn every other word opposite case
        let mut alt_case_word = String::with_capacity(word.len());
        for (i, c) in word.chars().enumerate() {
            if c.is_alphabetic() && i % 2 == 0 {
                if c.is_ascii_uppercase() {
                    alt_case_word.extend(c.to_lowercase());
                } else {
                    alt_case_word.extend(c.to_uppercase());
                }
            } else {
                alt_case_word.push(c);
            }
        }
        assert_eq!(classify(alt_case_word), token);
    }

    #[test]
    fn test_basic_tokens() {
        test_keyword_case_insensitive("IF", Token::If);
        test_keyword_case_insensitive("THEN", Token::Then);
        test_keyword_case_insensitive("SET", Token::Set);
        test_keyword_case_insensitive("RESET", Token::Reset);
        test_keyword_case_insensitive("ENERGIZE", Token::Energize);
        test_keyword_case_insensitive("AND", Token::And);
        test_keyword_case_insensitive("OR", Token::Or);
        test_keyword_case_insensitive("NOT", Token::Not);
        test_keyword_case_insensitive("(", Token::LeftParen);
        test_keyword_case_insensitive(")", Token::RightParen);
        test_keyword_case_insensitive(",", Token::Comma);
        test_keyword_case_insensitive(".", Token::Dot);
        test_keyword_case_insensitive(">=", Token::GreaterOrEqual);
        test_keyword_case_insensitive(">", Token::GreaterThan);
        test_keyword_case_insensitive("<=", Token::LessOrEqual);
        test_keyword_case_insensitive("<", Token::LessThan);
        test_keyword_case_insensitive("==", Token::EqualTo);
        test_keyword_case_insensitive("!=", Token::NotEqual);
        test_keyword_case_insensitive("=", Token::Assign);
    }

    #[test]
    fn test_identifier() {
        let ident = String::from("MotorFB");
        let token = classify(ident.to_string());
        let exp = Token::Ident(ident);
        assert_eq!(token, exp);
    }

    #[test]
    fn test_float_literal() {
        let word = String::from("3.14159");
        assert_eq!(classify_number(word.to_string()), Ok(Token::Real(word)));
    }

    #[test]
    fn test_int_literal() {
        let word = String::from("7382");
        assert_eq!(classify_number(word.to_string()), Ok(Token::Integer(word)));
    }

    fn assert_invalid_number(input: &str) {
        let result = classify_number(input.to_owned());
        assert!(
            result.is_err(),
            "expected {input:?} to fail, got {result:?}"
        );
    }

    #[test]
    fn test_rejects_non_finite_numbers() {
        for input in ["NaN", "nan", " NaN ", "inf", "-inf", "+Infinity", "1e999"] {
            assert_invalid_number(input);
        }
    }

    #[test]
    fn test_rejects_non_numeric_strings() {
        for input in ["", " \t\n", "Motor", "TRUE", "\"42\"", "12abc", "abc12"] {
            assert_invalid_number(input);
        }
    }

    #[test]
    fn test_rejects_malformed_numbers() {
        for input in ["+", "-", "--1", ".", "3.14.15", "1 2", "1e", "1e+", "1e2e3"] {
            assert_invalid_number(input);
        }
    }

    #[test]
    fn test_scientific_notation() {
        assert_eq!(
            classify_number("1e-5".to_owned()),
            Ok(Token::Real("1e-5".to_owned()))
        );
    }

    // LEXER TESTS

    #[test]
    fn test_lex_rung_keeps_final_identifier() {
        let tokens = lex("IF(START_PB OR DEBUG) THEN Motor.Running");
        assert_eq!(
            tokens,
            Ok(vec![
                Token::If,
                Token::LeftParen,
                Token::Ident("START_PB".to_string()),
                Token::Or,
                Token::Ident("DEBUG".to_string()),
                Token::RightParen,
                Token::Then,
                Token::Ident("Motor".to_string()),
                Token::Dot,
                Token::Ident("Running".to_string()),
            ])
        );
    }
    #[test]
    fn test_lex_compare_ignores_whitespace() {
        let expressions = vec!["3>5", "3 > 5", "3> 5", "3 >5"];

        let result = vec![
            Token::Integer(String::from("3")),
            Token::GreaterThan,
            Token::Integer(String::from("5")),
        ];

        for e in expressions {
            assert_eq!(lex(e).unwrap(), result);
        }
    }

    #[test]
    fn test_lex_operators_at_end_of_input() {
        for (input, expected) in [
            (">", Token::GreaterThan),
            ("<", Token::LessThan),
            ("=", Token::Assign),
            ("==", Token::EqualTo),
            ("!=", Token::NotEqual),
        ] {
            assert_eq!(lex(input), Ok(vec![expected]));
        }
        for input in ["!", "IF ! THEN Output", "Speed!100"] {
            assert!(lex(input).is_err());
        }
    }

    #[test]
    fn test_lex_signed_numbers_and_exponents() {
        assert_eq!(
            lex("1Engine<-10"),
            Ok(vec![
                Token::Ident("1Engine".to_string()),
                Token::LessThan,
                Token::Integer("-10".to_string()),
            ])
        );
        for number in ["-0.5", "1e5", "1e-5", "-1.5E+3"] {
            assert_eq!(lex(number), Ok(vec![Token::Real(number.to_string())]));
        }
        for invalid in ["-Motor", "1e+", "1e999"] {
            assert!(lex(invalid).is_err());
        }
    }

    #[test]
    fn test_lex_member_access_and_decimal() {
        let tokens = lex("EQU(Motor.Speed,3.14)");
        assert_eq!(
            tokens,
            Ok(vec![
                Token::Ident("EQU".to_string()),
                Token::LeftParen,
                Token::Ident("Motor".to_string()),
                Token::Dot,
                Token::Ident("Speed".to_string()),
                Token::Comma,
                Token::Real("3.14".to_string()),
                Token::RightParen,
            ])
        );
    }

    #[test]
    fn test_lex_string_literals() {
        let tokens = lex(r#"Log("Motor's running", 'Mode "Auto"', '')"#);
        assert_eq!(
            tokens,
            Ok(vec![
                Token::Ident("Log".to_string()),
                Token::LeftParen,
                Token::StringLiteral("Motor's running".to_string()),
                Token::Comma,
                Token::StringLiteral("Mode \"Auto\"".to_string()),
                Token::Comma,
                Token::StringLiteral(String::new()),
                Token::RightParen,
            ])
        );
    }

    #[test]
    fn test_lex_rejects_unknown_character() {
        assert!(lex("IF A @ B").is_err());
    }

    #[test]
    fn test_lex_mixed_arguments() {
        let tokens = lex("MotorFB(Motor, 100, 3.14, TRUE)");
        assert_eq!(
            tokens,
            Ok(vec![
                Token::Ident("MotorFB".to_string()),
                Token::LeftParen,
                Token::Ident("Motor".to_string()),
                Token::Comma,
                Token::Integer("100".to_string()),
                Token::Comma,
                Token::Real("3.14".to_string()),
                Token::Comma,
                Token::Bool(true),
                Token::RightParen,
            ])
        );
    }

    #[test]
    fn test_lex_rejects_unterminated_string() {
        for input in ["'unfinished", "\"unfinished", "'", "\"", "Log('mismatch\")"] {
            assert!(lex(input).is_err(), "expected {input:?} to be rejected");
        }
    }
}
