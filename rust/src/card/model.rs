#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExampleRole {
    User,
    Character,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExampleBlock {
    pub turns: Vec<(ExampleRole, String)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CardData {
    pub name: String,
    pub description: String,
    pub personality: String,
    pub scenario: String,
    pub first_message: Option<String>,
    pub alternate_greetings: Vec<String>,
    pub example_blocks: Vec<ExampleBlock>,
    pub tags: Vec<String>,
    pub creator: String,
    pub creator_notes: String,
    pub character_version: String,
    pub raw: serde_json::Value,
}
