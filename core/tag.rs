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

impl ProjectTags {
    pub fn count(&self) -> usize {
        self.local.len() + self.global.len()
    }

    pub fn find_tag(&self, name: &str) -> Option<&Tag> {
        self.local
            .iter()
            .chain(self.global.iter())
            .find(|t| t.name.eq_ignore_ascii_case(name))
    }

    pub fn resolve_tag(&self, name: &str) -> Result<&Tag, String> {
        let mut tag_parts = name.split('.');
        let tag_base = self
            .find_tag(
                tag_parts
                    .next()
                    .expect(format!("Invalid tag name {name}").as_str()),
            )
            .ok_or_else(|| format!("Failed to find base tag for {name}"))?;

        let mut tag = tag_base;
        for p in tag_parts {
            tag = tag
                .members
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(p))
                .ok_or_else(|| format!("Failed to find {p} member in udt {name}"))?;
        }

        Ok(tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Helpers
    fn get_test_project_tags() -> ProjectTags {
        let local = vec![
            Tag {
                name: String::from("Motor"),
                length: 1,
                data_type: String::from("Motor_UDT"),
                comment: Some(String::from("Motor Control")),
                members: vec![Tag {
                    name: String::from("Running"),
                    length: 1,
                    data_type: String::from("BOOL"),
                    members: vec![],
                    comment: Some(String::from("Motor is running")),
                }],
            },
            Tag {
                name: String::from("Debug"),
                length: 1,
                data_type: String::from("BOOL"),
                comment: Some(String::from("Debug tag")),
                members: vec![],
            },
        ];

        let global = vec![
            Tag {
                name: String::from("START_PB"),
                length: 1,
                data_type: String::from("BOOL"),
                comment: Some(String::from("Start button")),
                members: vec![],
            },
            Tag {
                name: String::from("STOP_PB"),
                length: 1,
                data_type: String::from("BOOL"),
                comment: Some(String::from("Stop button")),
                members: vec![],
            },
        ];
        ProjectTags { local, global }
    }

    // FIND TAG TESTS

    #[test]
    fn test_find_tag_searches_local_and_global_ignoring_case() {
        let tags = get_test_project_tags();

        assert_eq!(tags.find_tag("DEBUG").unwrap().name, "Debug");
        assert_eq!(tags.find_tag("start_pb").unwrap().name, "START_PB");
    }

    #[test]
    fn test_find_tag_prefers_local_over_global() {
        let mut tags = get_test_project_tags();
        tags.global[0].name = String::from("DEBUG");

        assert_eq!(tags.find_tag("DEBUG").unwrap().name, "Debug");
    }

    #[test]
    fn test_find_tag_returns_none_for_missing_and_member_names() {
        let tags = get_test_project_tags();

        assert_eq!(tags.find_tag("Missing"), None);
        assert_eq!(tags.find_tag("Running"), None);
    }

    // RESOLVER TESTS

    #[test]
    fn test_resolve_tag_without_members() {
        let tags = get_test_project_tags();

        assert_eq!(tags.resolve_tag("STOP_PB").unwrap().name, "STOP_PB");
    }

    #[test]
    fn test_resolves_nested_udt() {
        let tags = get_test_project_tags();
        let running_tag = tags.resolve_tag("Motor.Running");

        assert!(running_tag.is_ok());
        assert_eq!(running_tag.unwrap().name, "Running");
    }

    #[test]
    fn test_resolve_tag_follows_multiple_members_ignoring_case() {
        let mut tags = get_test_project_tags();
        let motor = tags.local.remove(0);
        tags.global.push(Tag {
            name: String::from("Line"),
            length: 1,
            data_type: String::from("Line_UDT"),
            comment: None,
            members: vec![motor],
        });

        let tag = tags.resolve_tag("line.MOTOR.running").unwrap();
        assert_eq!(tag.name, "Running");
        assert_eq!(tag.data_type, "BOOL");
    }

    #[test]
    fn test_resolve_tag_rejects_missing_tags_and_members() {
        let tags = get_test_project_tags();

        for path in [
            "",
            "Missing.Running",
            "Motor.Debug",
            "Motor.Running.Speed",
            "Motor.",
            "Motor..Running",
        ] {
            assert!(tags.resolve_tag(path).is_err(), "expected {path:?} to fail");
        }
    }
}
