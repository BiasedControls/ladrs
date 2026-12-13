use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rung {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,

    // Raw logic of the rung, not parsed or transpiled
    pub logic: String,

    // Translation / transpilation of the rung. Can be provided, otherwise built after
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub translation: String,
}

impl fmt::Display for Rung {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}\n {}\n {}",
            self.comment, self.logic, self.translation
        )?;
        Ok(())
    }
}
