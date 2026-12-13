use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rung {
    // Rung number in the program, useful if rungs are constructed out of order
    number: usize,

    #[serde(default, skip_serializing_if = "String::is_empty")]
    comment: String,

    // Raw logic of the rung, not parsed or transpiled
    logic: String,

    // Translation / transpilation of the rung. Can be provided, otherwise built after
    #[serde(default, skip_serializing_if = "String::is_empty")]
    translation: String,
}
