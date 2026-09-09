//! Tavern Helper metadata belongs to Core; browser snapshots are disposable projections.

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum TavernVariableScope {
    Global,
    Preset,
    Character,
    Chat,
    /// A canonical variant UUID, never a transient JavaScript floor number.
    Message {
        message_id: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TavernVariableVersion {
    pub scope: TavernVariableScope,
    pub owner: String,
    pub revision: String,
    /// Invalidates browser work after Core reopen or backup restore.
    pub epoch: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TavernVariableSnapshot {
    pub version: TavernVariableVersion,
    pub variables_json: String,
}
