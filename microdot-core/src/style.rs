//! Node style selected for a graph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeStyle {
    #[default]
    Business,
    Story,
    Compact,
}

impl NodeStyle {
    pub const ALL: [Self; 3] = [Self::Business, Self::Story, Self::Compact];

    pub fn name(self) -> &'static str {
        match self {
            Self::Business => "business",
            Self::Story => "story",
            Self::Compact => "compact",
        }
    }
}

impl std::str::FromStr for NodeStyle {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL.into_iter().find(|style| style.name().eq_ignore_ascii_case(value)).ok_or(())
    }
}
