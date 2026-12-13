use crate::rung::Rung;
use crate::tag::ProjectTags;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    name: String,
    version: String,

    // Tags are optional, this can be used just to parse logic
    #[serde(default)]
    tags: ProjectTags,

    rungs: Vec<Rung>,
}
