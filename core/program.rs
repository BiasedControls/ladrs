use std::fmt;

use crate::rung::Rung;
use crate::tag::ProjectTags;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Program {
    name: String,
    version: String,

    // Tags are optional, this can be used just to parse logic
    #[serde(default)]
    pub tags: ProjectTags,

    pub rungs: Vec<Rung>,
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
