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

fn classify(word: String) -> Token {
    // First check if it is a literal number
    // let number_literal = classify_number(word.to_string());
    // if number_literal.is_ok() {
    //     return number_literal.unwrap();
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

fn belongs_to_token(c: char) -> bool {
    return c.is_ascii_alphanumeric() || c == '_';
}

pub fn lex(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = input.char_indices().peekable();
    let mut word = String::new();

    while let Some((offset, c)) = chars.next() {
        match c {
            // Handle whitespace
            c if c.is_ascii_whitespace() => {
                if word.is_empty() {
                    continue;
                } else {
                    tokens.push(classify(word.to_string()));
                    word.clear();
                    continue;
                }
            }

            // Tags can start with a number or a letter, let the inner loop decide what this is
            c if belongs_to_token(c) => {
                word.push(c);
                let mut is_number = c.is_ascii_digit();

                while let Some((_, next)) = chars.peek().copied() {
                    // If next is not a part of a token, finalize the word and break
                    if !belongs_to_token(next) {
                        if !word.is_empty() {
                            // If it is a number, it could be a float, so continue on a dot
                            if is_number {
                                if next == '.' {
                                    word.push(next);
                                    chars.next();
                                    continue;
                                }
                                tokens.push(classify_number(word.to_string())?)
                            } else {
                                tokens.push(classify(word.to_string()));
                            }
                            word.clear();
                        }
                        break;
                    }

                    // Check if this is a literal number, or if this was just a tag that starts with a number
                    // Tags that start with a number is only allowed in siemens, but we just allow it here
                    // for now no matter way
                    if is_number && !next.is_ascii_digit() && next != '.' {
                        is_number = false;
                    }

                    word.push(next);
                    chars.next();
                }
            }

            // Punctuation
            '(' | ')' | '[' | ']' | ',' | '.' => {
                tokens.push(classify(String::from(c)));
                word.clear(); // For good measure?
            }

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
