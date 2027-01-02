use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectTags {
    #[serde(default, rename = "udt")]
    pub udts: Vec<UserDefinedType>,
    pub local: Vec<Tag>,
    pub global: Vec<Tag>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserDefinedType {
    name: String,
    comment: Option<String>,
    members: Vec<Tag>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub name: String,

    // An omitted length is a scalar. An explicit length of 1 is still an array.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<usize>,

    #[serde(rename = "type")]
    pub data_type: String,

    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagPath {
    pub base: String,
    pub parts: Vec<TagPart>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagPart {
    Member(String),
    Index(usize),
    Bit(usize),
}

impl fmt::Display for TagPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.base)?;
        for part in &self.parts {
            match part {
                TagPart::Member(name) => write!(f, ".{name}")?,
                TagPart::Index(index) => write!(f, "[{index}]")?,
                TagPart::Bit(bit) => write!(f, ".{bit}")?,
            }
        }
        Ok(())
    }
}

/// The declaration and the type left after applying every part of a path.
#[derive(Debug, PartialEq, Eq)]
pub struct ResolvedTag<'a> {
    pub definition: &'a Tag,
    pub data_type: &'a str,
    pub array_length: Option<usize>,
}

/// Scalar categories for type checking. The tag declaration retains the exact width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataType {
    Byte,
    Bool,
    Integer,
    Real,
    String,
}

impl<'a> ResolvedTag<'a> {
    fn new(definition: &'a Tag) -> Self {
        Self {
            definition,
            data_type: &definition.data_type,
            array_length: definition.length,
        }
    }
}

fn integer_bits(data_type: &str) -> Option<usize> {
    match data_type.to_ascii_uppercase().as_str() {
        "BYTE" | "SINT" | "USINT" => Some(8),
        "INT" | "UINT" | "WORD" => Some(16),
        "DINT" | "UDINT" | "DWORD" => Some(32),
        "LINT" | "ULINT" | "LWORD" => Some(64),
        _ => None,
    }
}

impl ProjectTags {
    pub fn count(&self) -> usize {
        self.local.len() + self.global.len()
    }

    pub fn find_udt(&self, name: &str) -> Option<&UserDefinedType> {
        self.udts
            .iter()
            .find(|udt| udt.name.eq_ignore_ascii_case(name))
    }

    /// Return every UDT once, visiting dependencies before their parents.
    /// Roots and sibling dependencies are visited in declaration order.
    /// Reject duplicate definitions, unknown member types, and circular dependencies.
    pub fn ordered_udts(&self) -> Result<Vec<&UserDefinedType>, String> {
        #[derive(Clone, Copy, PartialEq)]
        enum State {
            Unvisited,
            Visiting,
            Done,
        }

        let mut by_name = HashMap::with_capacity(self.udts.len());
        for (index, udt) in self.udts.iter().enumerate() {
            let name = udt.name.to_ascii_uppercase();
            if by_name.insert(name, index).is_some() {
                return Err(format!("Duplicate UDT definition '{}'", udt.name));
            }
        }

        let mut dependencies = Vec::with_capacity(self.udts.len());
        for udt in &self.udts {
            let mut children = Vec::new();
            for member in &udt.members {
                let ty = member.data_type.to_ascii_uppercase();
                if let Some(&child) = by_name.get(&ty) {
                    children.push(child);
                    continue;
                }
                // These PLC types can be declared even though they lack a scalar category.
                if !matches!(ty.as_str(), "WORD" | "DWORD" | "LWORD" | "TIME")
                    && DataType::from_str(&ty).is_err()
                {
                    return Err(format!(
                        "Unknown data type '{}' for member '{}.{}'",
                        member.data_type, udt.name, member.name
                    ));
                }
            }
            children.sort_unstable();
            dependencies.push(children.into_iter());
        }

        let mut ordered = Vec::with_capacity(self.udts.len());
        let mut state = vec![State::Unvisited; self.udts.len()];
        // Each parent's iterator resumes after its child has been emitted.
        let mut path = Vec::new();
        for root in 0..self.udts.len() {
            if state[root] == State::Done {
                continue;
            }
            path.push(root);
            while let Some(&index) = path.last() {
                state[index] = State::Visiting;
                let Some(child) = dependencies[index].next() else {
                    path.pop();
                    state[index] = State::Done;
                    ordered.push(&self.udts[index]);
                    continue;
                };
                match state[child] {
                    State::Unvisited => path.push(child),
                    State::Done => continue,
                    State::Visiting => {
                        let cycle = path
                            .iter()
                            .copied()
                            .skip_while(|&i| i != child)
                            .chain([child])
                            .map(|i| self.udts[i].name())
                            .collect::<Vec<_>>();
                        return Err(format!("Circular UDT dependency: {}", cycle.join(" -> ")));
                    }
                }
            }
        }
        Ok(ordered)
    }

    pub fn find_tag(&self, name: &str) -> Option<&Tag> {
        self.local
            .iter()
            .chain(self.global.iter())
            .find(|t| t.name.eq_ignore_ascii_case(name))
    }

    /// Resolve a standalone reference using the same syntax as a rung.
    pub fn resolve_tag(&self, name: &str) -> Result<ResolvedTag<'_>, String> {
        let path = name.parse::<TagPath>()?;
        self.resolve_path(&path)
    }

    /// Resolve a parsed reference without converting it back to text.
    pub fn resolve_path(&self, path: &TagPath) -> Result<ResolvedTag<'_>, String> {
        let base = self
            .find_tag(&path.base)
            .ok_or_else(|| format!("Unknown tag '{}' in '{path}'", path.base))?;
        let mut tag = ResolvedTag::new(base);

        for part in &path.parts {
            match part {
                TagPart::Index(index) => {
                    let length = tag.array_length.ok_or_else(|| {
                        format!(
                            "Cannot index '{}' in '{path}' because it is a scalar",
                            tag.definition.name
                        )
                    })?;
                    if *index >= length {
                        return Err(format!(
                            "Index {index} is out of bounds for '{}' of length {length} in '{path}'",
                            tag.definition.name
                        ));
                    }
                    // An element shares its array's type and member definitions.
                    tag.array_length = None;
                }
                _ if tag.array_length.is_some() => {
                    return Err(format!(
                        "Expected an index for array '{}' in '{path}'",
                        tag.definition.name
                    ));
                }
                TagPart::Member(name) => {
                    let udt = self
                        .udts
                        .iter()
                        .find(|udt| udt.name.eq_ignore_ascii_case(&tag.definition.data_type))
                        .ok_or_else(|| {
                            format!(
                                "Unknown data type '{}' for tag {}",
                                tag.definition.data_type, tag.definition.name
                            )
                        })?;

                    let member = udt
                        .members
                        .iter()
                        .find(|member| member.name.eq_ignore_ascii_case(name))
                        .ok_or_else(|| {
                            format!(
                                "Unknown member '{name}' of '{}' in '{path}'",
                                tag.definition.name
                            )
                        })?;
                    tag = ResolvedTag::new(member);
                }
                TagPart::Bit(bit) => {
                    let width = integer_bits(tag.data_type).ok_or_else(|| {
                        format!("Cannot select a bit of {} in '{path}'", tag.data_type)
                    })?;
                    if *bit >= width {
                        return Err(format!(
                            "Bit {bit} is out of range for {} in '{path}'. Expected 0 through {}",
                            tag.data_type,
                            width - 1
                        ));
                    }
                    tag.data_type = "BOOL";
                }
            }
        }

        Ok(tag)
    }
}

impl UserDefinedType {
    pub fn new(name: String, members: Vec<Tag>) -> Self {
        Self {
            name,
            comment: None,
            members,
        }
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn comment(&self) -> &Option<String> {
        &self.comment
    }
    pub fn members(&self) -> &Vec<Tag> {
        &self.members
    }
}

impl Tag {
    pub fn new(name: String, data_type: String) -> Self {
        Self {
            name,
            length: Some(1),
            data_type,
            comment: None,
        }
    }
}

impl DataType {
    pub fn from_str(data_type: &str) -> Result<Self, String> {
        match data_type.to_ascii_uppercase().as_str() {
            "STRING" => Ok(Self::String),
            "SINT" | "USINT" | "INT" | "UINT" | "DINT" | "UDINT" | "LINT" | "ULINT" => {
                Ok(Self::Integer)
            }
            "REAL" | "LREAL" => Ok(Self::Real),
            "BOOL" => Ok(Self::Bool),
            "BYTE" => Ok(Self::Byte),
            _ => Err(format!("Unsupported scalar type '{data_type}'")),
        }
    }

    pub(crate) fn is_numeric(self) -> bool {
        matches!(self, Self::Byte | Self::Integer | Self::Real)
    }
}

impl std::str::FromStr for DataType {
    type Err = String;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        DataType::from_str(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_types_ignore_case() {
        for (input, expected) in [
            ("bOoL", DataType::Bool),
            ("byte", DataType::Byte),
            ("string", DataType::String),
            ("Real", DataType::Real),
            ("lReAl", DataType::Real),
        ] {
            assert_eq!(DataType::from_str(input), Ok(expected));
        }
        for input in [
            "sint", "uSint", "int", "UInt", "DInt", "uDint", "lint", "ULINT",
        ] {
            assert_eq!(input.parse(), Ok(DataType::Integer), "{input}");
        }
        assert!(DataType::from_str("Motor_UDT").is_err());
    }

    // Helpers
    fn get_test_project_tags() -> ProjectTags {
        let udt = vec![UserDefinedType {
            name: "Motor_UDT".into(),
            comment: Some("Motor Ctrl".into()),
            members: vec![Tag {
                name: String::from("Running"),
                length: None,
                data_type: String::from("BOOL"),
                comment: Some(String::from("Motor is running")),
            }],
        }];

        let local = vec![
            Tag {
                name: String::from("Motor"),
                length: None,
                data_type: String::from("Motor_UDT"),
                comment: Some(String::from("Motor Control")),
            },
            Tag {
                name: String::from("Debug"),
                length: None,
                data_type: String::from("BOOL"),
                comment: Some(String::from("Debug tag")),
            },
        ];

        let global = vec![
            Tag {
                name: String::from("START_PB"),
                length: None,
                data_type: String::from("BOOL"),
                comment: Some(String::from("Start button")),
            },
            Tag {
                name: String::from("STOP_PB"),
                length: None,
                data_type: String::from("BOOL"),
                comment: Some(String::from("Stop button")),
            },
        ];
        ProjectTags {
            udts: udt,
            local,
            global,
        }
    }

    #[test]
    fn ordered_udts_visits_shared_dependencies_once_in_declaration_order() {
        let mut tags = ProjectTags::default();
        assert!(tags.ordered_udts().unwrap().is_empty());

        let udt = |name: &str, fields: &[(&str, &str)]| {
            let members = fields
                .iter()
                .map(|&(name, ty)| Tag::new(name.into(), ty.into()))
                .collect();
            UserDefinedType::new(name.into(), members)
        };
        tags.udts = vec![
            udt("Line", &[("Stations", "Station"), ("Drives", "Drive")]),
            udt("Drive", &[("Motor", "motor")]),
            udt("Station", &[("Motor", "MOTOR")]),
            udt("Motor", &[("Running", "bOoL"), ("Faults", "DINT")]),
            udt("Spare", &[("Flags", "Word"), ("Delay", "Time")]),
        ];

        let ordered = tags.ordered_udts().unwrap();
        let names: Vec<_> = ordered.into_iter().map(UserDefinedType::name).collect();
        assert_eq!(names, ["Motor", "Drive", "Station", "Line", "Spare"]);
    }

    #[test]
    fn ordered_udts_rejects_duplicate_names_ignoring_case() {
        let mut tags = get_test_project_tags();
        tags.udts
            .push(UserDefinedType::new("motor_udt".into(), vec![]));

        let error = tags.ordered_udts().unwrap_err();
        assert!(error.contains("Duplicate") && error.contains("motor_udt"));
    }

    #[test]
    fn ordered_udts_identifies_the_member_with_an_unknown_type() {
        let mut tags = get_test_project_tags();
        tags.udts[0].members[0].data_type = "Missing".into();

        let error = tags.ordered_udts().unwrap_err();
        assert!(error.contains("Missing") && error.contains("Motor_UDT.Running"));
    }

    #[test]
    fn ordered_udts_reports_direct_and_indirect_cycles() {
        let mut tags = get_test_project_tags();
        tags.udts[0].members[0].data_type = "motor_udt".into();
        let error = tags.ordered_udts().unwrap_err();
        assert!(error.contains("Motor_UDT -> Motor_UDT"));

        tags.udts[0].members[0].data_type = "Drive".into();
        tags.udts.push(UserDefinedType::new(
            "Drive".into(),
            vec![Tag::new("Motor".into(), "Motor_UDT".into())],
        ));
        let error = tags.ordered_udts().unwrap_err();
        assert!(error.contains("Motor_UDT -> Drive -> Motor_UDT"));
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
    fn test_integer_bit_bounds() {
        let mut tags = get_test_project_tags();
        for (data_type, width) in [
            ("bYte", 8),
            ("SINT", 8),
            ("INT", 16),
            ("dint", 32),
            ("LINT", 64),
            ("Word", 16),
            ("DWord", 32),
            ("LWord", 64),
        ] {
            tags.local[1].data_type = data_type.into();
            let high_bit = format!("Debug.{}", width - 1);
            let bit = tags.resolve_tag(&high_bit).unwrap();
            assert_eq!(bit.data_type, "BOOL");
            assert_eq!(bit.definition.data_type, data_type);
            assert!(tags.resolve_tag(&format!("Debug.{width}")).is_err());
        }
    }

    #[test]
    fn test_index_selects_an_element_without_changing_the_declaration() {
        let mut tags = get_test_project_tags();
        assert!(tags.resolve_tag("Motor[0]").is_err());
        tags.local[0].length = Some(1);

        let array = tags.resolve_tag("Motor").unwrap();
        assert_eq!(array.array_length, Some(1));
        let element = tags.resolve_tag("Motor[0]").unwrap();
        assert_eq!(element.array_length, None);
        assert_eq!(element.data_type, "Motor_UDT");
        assert_eq!(element.definition.length, Some(1));
        assert_eq!(
            tags.resolve_tag("Motor[0].Running").unwrap().data_type,
            "BOOL"
        );

        for path in [
            "Motor[1]",
            "Motor.Running",
            "Motor[0][0]",
            "Motor[0].Running.0",
        ] {
            assert!(tags.resolve_tag(path).is_err(), "expected {path} to fail");
        }
    }

    #[test]
    fn test_resolve_bit_in_array_of_udts() {
        let mut tags = get_test_project_tags();
        tags.local[0].length = Some(4);
        tags.udts[0].members.push(Tag {
            name: "Faults".into(),
            length: Some(2),
            data_type: "DINT".into(),
            comment: None,
        });

        let path = "MOTOR[3].faults[1].31".parse().unwrap();
        let bit = tags.resolve_path(&path).unwrap();
        assert_eq!(bit.definition.name, "Faults");
        assert_eq!(bit.data_type, "BOOL");
        assert_eq!(bit.array_length, None);

        for path in [
            "Motor[4].Faults[0].0",
            "Motor[0].Faults[2].0",
            "Motor[0].Faults.0",
            "Motor[0].Faults[1].32",
            "Motor[0].0",
        ] {
            let error = tags.resolve_tag(path).unwrap_err();
            assert!(error.contains(path), "{error}");
        }
    }

    #[test]
    fn test_resolve_tag_without_members() {
        let tags = get_test_project_tags();

        assert_eq!(
            tags.resolve_tag("STOP_PB").unwrap().definition.name,
            "STOP_PB"
        );
    }

    #[test]
    fn test_resolves_nested_udt() {
        let tags = get_test_project_tags();
        let running_tag = tags.resolve_tag("Motor.Running");

        assert!(running_tag.is_ok());
        assert_eq!(running_tag.unwrap().definition.name, "Running");
    }

    #[test]
    fn test_resolve_tag_follows_multiple_members_ignoring_case() {
        let mut tags = get_test_project_tags();
        tags.udts.push(UserDefinedType::new(
            "Line_UDT".into(),
            vec![tags.local[0].clone()],
        ));
        tags.global.push(Tag {
            name: String::from("Line"),
            length: None,
            data_type: String::from("Line_UDT"),
            comment: None,
        });

        let tag = tags.resolve_tag("line.MOTOR.running").unwrap();
        assert_eq!(tag.definition.name, "Running");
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
