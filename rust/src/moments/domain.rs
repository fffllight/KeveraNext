use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MomentPost {
    pub id: String,
    pub author_character_id: Option<String>,
    pub created_at_ms: i64,
    pub body: String,
    pub image_prompt: Option<String>,
    pub model: Option<String>,
    pub prompt_version: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MomentReaction {
    pub id: String,
    pub moment_id: String,
    pub author_character_id: Option<String>,
    pub kind: String, // "like" | "comment"
    pub body: String,
    pub reply_to_id: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum MomentAuthorView {
    Character {
        id: String,
        name: String,
        image_asset_id: Option<String>,
    },
    User {
        name: String,
    },
}

impl MomentAuthorView {
    pub fn name(&self) -> &str {
        match self {
            Self::Character { name, .. } => name,
            Self::User { name } => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MomentReactionView {
    pub id: String,
    pub moment_id: String,
    pub author: MomentAuthorView,
    pub kind: String, // "like" | "comment"
    pub body: String,
    pub reply_to_id: Option<String>,
    pub reply_to_author_name: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MomentImageView {
    pub asset_id: String,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MomentPostView {
    pub id: String,
    pub author: MomentAuthorView,
    pub created_at_ms: i64,
    pub body: String,
    pub image_prompt: Option<String>,
    pub images: Vec<MomentImageView>,
    pub model: Option<String>,
    pub prompt_version: String,
    pub likes: Vec<MomentAuthorView>,
    pub user_liked: bool,
    pub comments: Vec<MomentReactionView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MomentJobStepView {
    pub job_id: String,
    pub character_id: String,
    pub character_name: String,
    pub action: String, // 'post'|'comment'|'reply'|'banter'|'regenerate'|'outreach'
    pub state: String,  // 'pending'|'running'|'answered'|'failed'
    pub not_before_ms: i64,
    pub outcome_json: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MomentJobView {
    pub id: String,
    pub kind: String, // 'post'|'reactions'|'replies'|'banter'|'regenerate'|'outreach'
    pub state: String, // 'queued'|'running'|'done'|'partial'|'failed'|'cancelled'
    pub payload_json: String,
    pub model: Option<String>,
    pub error: Option<String>,
    pub created_at_ms: i64,
    pub finished_at_ms: Option<i64>,
    pub steps: Vec<MomentJobStepView>,
    pub completed_steps: u32,
    pub total_steps: u32,
    pub failed_steps: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MomentWatchEvent {
    pub revision: u64,
}
