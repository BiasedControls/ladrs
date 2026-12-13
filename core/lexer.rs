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

    // Punctuation
    LeftParen,
    RightParen,
    LeftBracket, // Brackets show a branch level. Similar to OR
    RightBracket,
    Dot,
    Comma,

    // Identifiers
    Ident(String),

    // Literals
    Integer(String),
    Real(String),
    Bool(bool),
}

fn classify(word: String) -> Token {
    // // Handle string literals before checking
    // if word.starts_with("'") && word.ends_with("'") {
    //     return Token::Str(word);
    // }
    // if word.starts_with('"') && word.ends_with('"') {
    //     return Token::Str(word);
    // }

    let upper_word = word.to_ascii_uppercase();

    match upper_word.as_str() {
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

        // Identifiers are not uppercase, so use original word
        _ => Token::Ident(word),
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
