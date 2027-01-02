use std::fmt;

use crate::rung::Rung;
use crate::tag::ProjectTags;
use crate::{lexer, parser, semantic};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub name: String,
    pub version: String,

    // Tags are optional, this can be used just to parse logic
    #[serde(default)]
    pub tags: ProjectTags,

    // A data block can consist entirely of tag declarations.
    #[serde(default)]
    pub rungs: Vec<Rung>,
}

impl Program {
    /// Keep the original comments alongside the parsed logic in source order.
    pub fn parse_rungs(&self, strict: bool) -> Result<Vec<(&Rung, parser::ParsedRung)>, String> {
        let mut parsed = Vec::new();
        for (index, rung) in self.rungs.iter().enumerate() {
            let number = index + 1;
            let tokens = lexer::lex(&rung.logic)
                .map_err(|error| format!("Failed to lex rung {number}. {error}"))?;
            let logic = parser::parse(tokens)
                .map_err(|error| format!("Failed to parse rung {number}. {error}"))?;
            if strict {
                semantic::validate_paths(&logic, &self.tags)
                    .map_err(|error| format!("Failed to validate rung {number}. {error}"))?;
            }
            parsed.push((rung, logic));
        }
        Ok(parsed)
    }
}

impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (v{})", self.name, self.version)?;
        for (i, r) in self.rungs.iter().enumerate() {
            write!(f, "\n [{}]: {r}", i + 1)?;
        }
        Ok(())
    }
}
