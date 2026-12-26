use super::access;
use crate::parser::{Action, ComparisonOperator, Expression};
use crate::tag::ProjectTags;

/// One FlgNet per rung. A wire starts with a source and can feed several pins.
struct Network<'a> {
    tags: &'a ProjectTags,
    next_id: usize,
    accesses: String,
    parts: String,
    wires: Vec<String>,
}

pub(super) fn generate(logic: &Expression, tags: &ProjectTags) -> Result<String, String> {
    // TIA represents a blank LAD network with an empty NetworkSource.
    if let Expression::Action(Action::Call { name, arguments }) = logic
        && name.eq_ignore_ascii_case("NOP")
        && arguments.is_empty()
    {
        return Ok(String::new());
    }
    let mut net = Network {
        tags,
        next_id: 21,
        accesses: String::new(),
        parts: String::new(),
        wires: vec!["<Powerrail />".into()],
    };
    net.expression(logic, 0, false, false)?;
    let mut xml = format!(
        "<FlgNet xmlns=\"http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v4\">\n<Parts>\n{}{}</Parts>\n<Wires>\n",
        net.accesses, net.parts
    );
    for (index, wire) in net.wires.iter().enumerate() {
        let id = net.next_id + index;
        xml.push_str(&format!("<Wire UId=\"{id}\">{wire}</Wire>\n"));
    }
    xml.push_str("</Wires>\n</FlgNet>");
    Ok(xml)
}

fn pin(id: usize, name: &str) -> String {
    format!(r#"<NameCon UId="{id}" Name="{name}" />"#)
}

impl Network<'_> {
    fn id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn part(&mut self, name: &str, body: &str) -> usize {
        let id = self.id();
        let attributes = if name == "Move" {
            " DisabledENO=\"true\""
        } else {
            ""
        };
        self.parts.push_str(&format!(
            "<Part Name=\"{name}\" UId=\"{id}\"{attributes}>{body}</Part>\n"
        ));
        id
    }

    // Return the wire index so downstream parts can share this output.
    fn output(&mut self, part: usize) -> usize {
        let wire = self.wires.len();
        self.wires.push(pin(part, "out"));
        wire
    }

    fn operand(&mut self, expr: &Expression, part: usize, name: &str) -> Result<(), String> {
        let id = self.id();
        self.accesses
            .push_str(&access::operand(self.tags, expr, id)?);
        self.wires
            .push(format!("<IdentCon UId=\"{id}\" />{}", pin(part, name)));
        Ok(())
    }

    fn join(&mut self, levels: &[usize]) -> usize {
        if levels.iter().all(|wire| *wire == levels[0]) {
            return levels[0];
        }
        let part = self.part(
            "O",
            &format!(
                "<TemplateValue Name=\"Card\" Type=\"Cardinality\">{}</TemplateValue>",
                levels.len()
            ),
        );
        for (index, wire) in levels.iter().enumerate() {
            self.wires[*wire].push_str(&pin(part, &format!("in{}", index + 1)));
        }
        self.output(part)
    }

    fn expression(
        &mut self,
        expr: &Expression,
        input: usize,
        negated: bool,
        continues: bool,
    ) -> Result<usize, String> {
        match expr {
            Expression::Not(inner) => self.expression(inner, input, !negated, continues),
            Expression::Series { instructions }
            | Expression::Branch {
                levels: instructions,
            } => {
                // Negating a group exchanges series and parallel wiring.
                let parallel = matches!(expr, Expression::Branch { .. }) != negated;
                if parallel {
                    let mut levels = Vec::new();
                    for child in instructions {
                        levels.push(self.expression(child, input, negated, continues)?);
                    }
                    // Parallel outputs terminate independently. Only rejoin for a shared suffix.
                    Ok(if continues { self.join(&levels) } else { input })
                } else {
                    let mut wire = input;
                    for (index, child) in instructions.iter().enumerate() {
                        let more = continues || index + 1 < instructions.len();
                        wire = self.expression(child, wire, negated, more)?;
                    }
                    Ok(wire)
                }
            }
            Expression::Tag(_) | Expression::Bool(_) => {
                let body = if negated {
                    "<Negated Name=\"operand\" />"
                } else {
                    ""
                };
                let contact = self.part("Contact", body);
                self.wires[input].push_str(&pin(contact, "in"));
                self.operand(expr, contact, "operand")?;
                Ok(self.output(contact))
            }
            Expression::Comparison {
                left,
                operator,
                right,
            } => self.comparison(input, left, operator, right, negated),
            Expression::Call { name, arguments } => {
                use ComparisonOperator::*;
                let operator = match name.to_ascii_uppercase().as_str() {
                    "EQ" | "EQU" => Equal,
                    "NE" | "NEQ" => NotEqual,
                    "GT" | "GRT" => GreaterThan,
                    "GE" | "GEQ" => GreaterOrEqual,
                    "LT" | "LES" => LessThan,
                    "LE" | "LEQ" => LessOrEqual,
                    _ => return Err(format!("Unsupported Siemens condition '{name}'")),
                };
                let [left, right] = arguments.as_slice() else {
                    return Err(format!(
                        "Expected two operands for Siemens comparison '{name}'"
                    ));
                };
                self.comparison(input, left, &operator, right, negated)
            }
            Expression::Action(action) => {
                self.action(action, input)?;
                // A Siemens coil terminates its leg. Subsequent logic taps the same input.
                Ok(input)
            }
            _ => Err("Expected a Siemens ladder instruction, found a value".into()),
        }
    }

    fn action(&mut self, action: &Action, input: usize) -> Result<(), String> {
        match action {
            Action::Energize(path) | Action::Set(path) | Action::Reset(path) => {
                let name = match action {
                    Action::Set(_) => "SCoil",
                    Action::Reset(_) => "RCoil",
                    _ => "Coil",
                };
                let coil = self.part(name, "");
                self.wires[input].push_str(&pin(coil, "in"));
                let id = self.id();
                self.accesses
                    .push_str(&access::variable(self.tags, path, id)?);
                self.wires
                    .push(format!("<IdentCon UId=\"{id}\" />{}", pin(coil, "operand")));
            }
            Action::Call { name, arguments } => {
                if !name.eq_ignore_ascii_case("MOVE") {
                    return Err(format!("Unsupported Siemens action '{name}'"));
                }
                let [source, Expression::Tag(destination)] = arguments.as_slice() else {
                    return Err("Expected MOVE(source, destination_tag)".into());
                };
                let part = self.part(
                    "Move",
                    "<TemplateValue Name=\"Card\" Type=\"Cardinality\">1</TemplateValue>",
                );
                self.wires[input].push_str(&pin(part, "en"));
                self.operand(source, part, "in")?;
                let id = self.id();
                self.accesses
                    .push_str(&access::variable(self.tags, destination, id)?);
                self.wires
                    .push(format!("{}<IdentCon UId=\"{id}\" />", pin(part, "out1")));
            }
        }
        Ok(())
    }

    fn comparison(
        &mut self,
        input: usize,
        left: &Expression,
        operator: &ComparisonOperator,
        right: &Expression,
        negated: bool,
    ) -> Result<usize, String> {
        use ComparisonOperator::*;
        let lhs = access::datatype(self.tags, left);
        let rhs = access::datatype(self.tags, right);
        if matches!(operator, Equal | NotEqual) {
            let unequal = matches!(operator, NotEqual) != negated;
            match (left, right) {
                (Expression::Bool(value), expr) | (expr, Expression::Bool(value)) => {
                    return self.expression(expr, input, *value == unequal, true);
                }
                _ if lhs == Some("Bool") && rhs == Some("Bool") => {
                    // Equality also holds when both contacts are off.
                    let mut levels = Vec::new();
                    for invert in [false, true] {
                        let wire = self.expression(left, input, invert, true)?;
                        levels.push(self.expression(right, wire, invert != unequal, true)?);
                    }
                    return Ok(self.join(&levels));
                }
                _ => {}
            }
        }
        let name = match (operator, negated) {
            (Equal, false) | (NotEqual, true) => "Eq",
            (NotEqual, false) | (Equal, true) => "Ne",
            (GreaterThan, false) | (LessOrEqual, true) => "Gt",
            (GreaterOrEqual, false) | (LessThan, true) => "Ge",
            (LessThan, false) | (GreaterOrEqual, true) => "Lt",
            (LessOrEqual, false) | (GreaterThan, true) => "Le",
        };
        // A literal adapts to the declared type of the tag it is compared with.
        let ty = if matches!(right, Expression::Tag(_)) {
            rhs.or(lhs)
        } else {
            lhs.or(rhs)
        };
        let body = match ty {
            Some(ty) => {
                format!("<TemplateValue Name=\"SrcType\" Type=\"Type\">{ty}</TemplateValue>")
            }
            None => "<AutomaticTyped Name=\"SrcType\" />".into(),
        };
        let part = self.part(name, &body);
        self.wires[input].push_str(&pin(part, "pre"));
        self.operand(left, part, "in1")?;
        self.operand(right, part, "in2")?;
        Ok(self.output(part))
    }
}
