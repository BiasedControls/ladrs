use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectTags {
    pub local: Vec<Tag>,
    pub global: Vec<Tag>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tag {
    pub name: String,

    // Number of members if an array, default to 1
    #[serde(default = "default_length")]
    pub length: usize,

    #[serde(rename = "type")]
    pub data_type: String,

    pub comment: Option<String>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Tag>,
}

fn default_length() -> usize {
    return 1;
}
