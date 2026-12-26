use crate::parser::{Action, ComparisonOperator, Expression, ParsedRung};
use crate::tag::{ProjectTags, TagPath};

pub(super) struct Ladder<'a> {
    pub tags: &'a ProjectTags,
    pub major: u16,
}

impl Ladder<'_> {
    pub fn generate_rung(&self, rung: &ParsedRung) -> Result<String, String> {
        let mut output = String::new();
        self.generate_expression(&rung.logic, false, &mut output)?;
        output.push(';');
        Ok(output)
    }

    fn generate_expression(
        &self,
        expression: &Expression,
        negated: bool,
        output: &mut String,
    ) -> Result<(), String> {
        match expression {
            Expression::Tag(path) => {
                let contact = if negated { "XIO" } else { "XIC" };
                output.push_str(&format!("{contact}({path})"));
            }
            Expression::Not(inner) => self.generate_expression(inner, !negated, output)?,
            Expression::Series { instructions }
            | Expression::Branch {
                levels: instructions,
            } => {
                // De Morgan's law: NOT (A OR B) becomes NOT A AND NOT B, and vice versa.
                let parallel = matches!(expression, Expression::Branch { .. }) != negated;
                if parallel {
                    output.push('[');
                }
                for (index, child) in instructions.iter().enumerate() {
                    if parallel && index > 0 {
                        output.push(',');
                    }
                    self.generate_expression(child, negated, output)?;
                }
                if parallel {
                    output.push(']');
                }
            }
            Expression::Comparison {
                left,
                operator,
                right,
            } => {
                self.comparison(left, operator, right, negated, output)?;
            }
            Expression::Bool(value) => {
                // A constant comparison also works as a level inside a branch.
                let op = if *value != negated { "EQ" } else { "NE" };
                output.push_str(&format!("{}(0,0)", self.mnemonic(op)));
            }
            Expression::Action(Action::Energize(path)) => output.push_str(&format!("OTE({path})")),
            Expression::Action(Action::Set(path)) => output.push_str(&format!("OTL({path})")),
            Expression::Action(Action::Reset(path)) => output.push_str(&format!("OTU({path})")),
            Expression::Call { name, arguments }
            | Expression::Action(Action::Call { name, arguments }) => {
                if negated {
                    return Err(format!("Cannot negate the instruction '{name}'"));
                }
                let mut args = Vec::new();
                for argument in arguments {
                    args.push(operand(argument).map_err(|e| format!("In {name}: {e}"))?);
                }
                output.push_str(&format!("{}({})", self.mnemonic(name), args.join(",")));
            }
            _ => return Err("Expected a ladder instruction, found a value".into()),
        }
        Ok(())
    }

    fn comparison(
        &self,
        left: &Expression,
        operator: &ComparisonOperator,
        right: &Expression,
        negated: bool,
        output: &mut String,
    ) -> Result<(), String> {
        use ComparisonOperator::*;
        // BOOL comparisons use contacts. EQ and NE take numeric or string operands.
        if matches!(operator, Equal | NotEqual) {
            let unequal = matches!(operator, NotEqual) != negated;
            match (left, right) {
                (Expression::Bool(value), expr) | (expr, Expression::Bool(value)) => {
                    let invert = if unequal { *value } else { !*value };
                    return self.generate_expression(expr, invert, output);
                }
                (Expression::Tag(a), Expression::Tag(b)) if self.is_bool(a) && self.is_bool(b) => {
                    let (on, off) = if unequal {
                        ("XIO", "XIC")
                    } else {
                        ("XIC", "XIO")
                    };
                    output.push_str(&format!("[XIC({a}){on}({b}),XIO({a}){off}({b})]"));
                    return Ok(());
                }
                _ => {}
            }
        }

        let op = match (operator, negated) {
            (Equal, false) | (NotEqual, true) => "EQ",
            (NotEqual, false) | (Equal, true) => "NE",
            (GreaterThan, false) | (LessOrEqual, true) => "GT",
            (GreaterOrEqual, false) | (LessThan, true) => "GE",
            (LessThan, false) | (GreaterOrEqual, true) => "LT",
            (LessOrEqual, false) | (GreaterThan, true) => "LE",
        };
        let instruction = self.mnemonic(op);
        output.push_str(&format!(
            "{instruction}({},{})",
            operand(left)?,
            operand(right)?
        ));
        Ok(())
    }

    fn is_bool(&self, path: &TagPath) -> bool {
        self.tags
            .resolve_path(path)
            .is_ok_and(|t| t.array_length.is_none() && t.data_type.eq_ignore_ascii_case("BOOL"))
    }

    // Logix renamed comparison instructions in v36. Older examples also use EQU(...).
    fn mnemonic<'a>(&self, name: &'a str) -> &'a str {
        let (modern, legacy) = match name.to_ascii_uppercase().as_str() {
            "EQ" | "EQU" => ("EQ", "EQU"),
            "NE" | "NEQ" => ("NE", "NEQ"),
            "GT" | "GRT" => ("GT", "GRT"),
            "GE" | "GEQ" => ("GE", "GEQ"),
            "LT" | "LES" => ("LT", "LES"),
            "LE" | "LEQ" => ("LE", "LEQ"),
            _ => return name,
        };
        if self.major >= 36 { modern } else { legacy }
    }
}

// A tag used as an operand is its path, without an XIC around it.
fn operand(expr: &Expression) -> Result<String, String> {
    match expr {
        Expression::Tag(path) => Ok(path.to_string()),
        Expression::Integer(value) | Expression::Real(value) => Ok(value.clone()),
        Expression::Bool(value) => Ok(u8::from(*value).to_string()),
        Expression::StringLiteral(value) => {
            let escaped = value
                .replace('$', "$$")
                .replace('\'', "$'")
                .replace('\n', "$L")
                .replace('\r', "$R");
            Ok(format!("'{escaped}'"))
        }
        _ => Err("Expected a tag or literal operand. Move nested logic to a separate rung".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer, parser};

    fn generate(logic: &str, major: u16) -> String {
        let rung = parser::parse(lexer::lex(logic).unwrap()).unwrap();
        Ladder {
            tags: &ProjectTags::default(),
            major,
        }
        .generate_rung(&rung)
        .unwrap()
    }

    #[test]
    fn preserves_nested_levels_and_action_order() {
        for (source, expected) in [
            ("Running", "OTE(Running);"),
            ("IF A THEN B IF C THEN Z", "XIC(A)OTE(B)XIC(C)OTE(Z);"),
            ("IF A OR B OR C THEN Z", "[XIC(A),XIC(B),XIC(C)]OTE(Z);"),
            ("IF A OR [B OR C] THEN Z", "[XIC(A),[XIC(B),XIC(C)]]OTE(Z);"),
            (
                "IF [A OR Ready[0] AND [B OR C]] AND NOT AlarmBits.0 THEN Running",
                "[XIC(A),XIC(Ready[0])[XIC(B),XIC(C)]]XIO(AlarmBits.0)OTE(Running);",
            ),
            (
                "IF A AND [B THEN SET X, C THEN RESET Y] THEN Z",
                "XIC(A)[XIC(B)OTL(X),XIC(C)OTU(Y)]OTE(Z);",
            ),
            ("IF NOT (A AND NOT B) THEN Z", "[XIO(A),XIC(B)]OTE(Z);"),
            (
                "IF NOT (A OR Count >= 2) THEN Z",
                "XIO(A)LT(Count,2)OTE(Z);",
            ),
            (
                "IF Ready == FALSE THEN StartMotor(Motors[2], 100, 3.14, TRUE, 'Auto')",
                "XIO(Ready)StartMotor(Motors[2],100,3.14,1,'Auto');",
            ),
        ] {
            assert_eq!(generate(source, 36), expected, "{source}");
        }
    }

    #[test]
    fn comparison_names_follow_the_logix_version() {
        for (op, new, old) in [
            ("==", "EQ", "EQU"),
            ("!=", "NE", "NEQ"),
            (">", "GT", "GRT"),
            (">=", "GE", "GEQ"),
            ("<", "LT", "LES"),
            ("<=", "LE", "LEQ"),
        ] {
            let logic = format!("IF Tank.Level {op} -3.5 THEN Light");
            assert_eq!(
                generate(&logic, 36),
                format!("{new}(Tank.Level,-3.5)OTE(Light);")
            );
            assert_eq!(
                generate(&logic, 35),
                format!("{old}(Tank.Level,-3.5)OTE(Light);")
            );
        }
        assert_eq!(generate("IF EQU(X, 5) THEN Y", 36), "EQ(X,5)OTE(Y);");
    }
}
