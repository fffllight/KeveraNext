use serde::{Deserialize, Serialize};

pub const DEFAULT_POST_PROMPT: &str = "请以好友第一人称发一条朋友圈。写你自己生活里的一个片段：刚发生的一件小事、此刻的情绪，或者随手看到的东西。细节可以自己编，只要符合好友的身份、处境和说话方式就行——你有自己的生活，它不需要有人在场。像真人随手发的动态：短、具体、有画面或有情绪，可以没头没尾，不必解释前因后果。不要写成对某人说话，不要提到聊天、对话或「有人跟我说」，也不要总结最近发生了什么。正文控制在 80 字以内，不要标题、不要话题标签、不要 Markdown。同时给出一句配图的英文提示词，描述这条动态配的那张照片（场景、光线、氛围），不要出现文字或水印。";

pub const DEFAULT_COMMENT_PROMPT: &str = "你看到好友发了一条朋友圈，决定要不要点赞、要不要评论。点赞和评论都随意：可以只点赞、只评论、都做，也可以什么都不做——像真人一样有选择。评论用你自己的语气，短、口语化，可以只是一句感叹或调侃，不超过 40 字。以 JSON 返回：{\"like\": true/false, \"comment\": \"...\"}，不评论时 comment 为空字符串。";

pub const DEFAULT_REPLY_PROMPT: &str = "有人在朋友圈的评论里对你说话，回应它。用你自己的语气，短、口语化，不超过 60 字，像真人随手回的一句。只输出评论正文。";

pub const DEFAULT_OUTREACH_PROMPT: &str = "你看到这条朋友圈后，决定私下给{user}发一条消息。这是你们这次对话的第一句，短、自然，不超过 100 字，只输出消息正文。";

pub const DEFAULT_USER_DISPLAY_NAME: &str = "我";
pub const DEFAULT_CONCURRENCY: u32 = 2;
pub const MIN_CONCURRENCY: u32 = 1;
pub const MAX_CONCURRENCY: u32 = 6;
pub const IMAGE_PROMPT_PLACEHOLDER: &str = "{{prompt}}";
pub const IMAGE_SEED_PLACEHOLDER: &str = "{{seed}}";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageToolPreset {
    pub server_id: String,
    pub tool_name: String,
    pub arguments: serde_json::Value,
}

impl ImageToolPreset {
    pub fn validate(&self) -> Result<(), crate::error::CoreError> {
        if self.server_id.trim().is_empty() || self.tool_name.trim().is_empty() {
            return Err(crate::error::CoreError::invalid_input(
                "Image server and tool are required.",
            ));
        }
        if !self.arguments.is_object() {
            return Err(crate::error::CoreError::invalid_input(
                "Image tool arguments must be a JSON object.",
            ));
        }
        fn contains_prompt(value: &serde_json::Value) -> bool {
            match value {
                serde_json::Value::String(value) => value.contains(IMAGE_PROMPT_PLACEHOLDER),
                serde_json::Value::Array(values) => values.iter().any(contains_prompt),
                serde_json::Value::Object(values) => values.values().any(contains_prompt),
                _ => false,
            }
        }
        if !contains_prompt(&self.arguments) {
            return Err(crate::error::CoreError::invalid_input(format!(
                "Image tool arguments must contain {IMAGE_PROMPT_PLACEHOLDER}."
            )));
        }
        Ok(())
    }

    pub fn render_arguments(&self, prompt: &str, seed: u32) -> serde_json::Value {
        fn render(value: &serde_json::Value, prompt: &str, seed: u32) -> serde_json::Value {
            match value {
                serde_json::Value::String(value) if value == IMAGE_PROMPT_PLACEHOLDER => {
                    serde_json::Value::String(prompt.to_owned())
                }
                serde_json::Value::String(value) if value == IMAGE_SEED_PLACEHOLDER => {
                    serde_json::Value::Number(seed.into())
                }
                serde_json::Value::String(value) => serde_json::Value::String(
                    value
                        .replace(IMAGE_PROMPT_PLACEHOLDER, prompt)
                        .replace(IMAGE_SEED_PLACEHOLDER, &seed.to_string()),
                ),
                serde_json::Value::Array(values) => serde_json::Value::Array(
                    values
                        .iter()
                        .map(|value| render(value, prompt, seed))
                        .collect(),
                ),
                serde_json::Value::Object(values) => serde_json::Value::Object(
                    values
                        .iter()
                        .map(|(key, value)| (key.clone(), render(value, prompt, seed)))
                        .collect(),
                ),
                value => value.clone(),
            }
        }

        render(&self.arguments, prompt, seed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BanterLevel {
    Off,
    #[default]
    Normal,
    Lively,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderPreset {
    pub kind: String, // "openai_compatible" | "gemini"
    pub base_url: Option<String>,
    pub api_key: String,
    pub model: String,
    #[serde(default)]
    pub allow_insecure_http: bool,
    #[serde(default)]
    pub profile_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MomentSettings {
    #[serde(default)]
    pub model_preset: Option<ProviderPreset>,
    #[serde(default)]
    pub image_tool: Option<ImageToolPreset>,
    #[serde(default = "default_post_prompt")]
    pub post_prompt: String,
    #[serde(default = "default_comment_prompt")]
    pub comment_prompt: String,
    #[serde(default = "default_reply_prompt")]
    pub reply_prompt: String,
    #[serde(default = "default_outreach_prompt")]
    pub outreach_prompt: String,
    #[serde(default = "default_true")]
    pub auto_reply: bool,
    #[serde(default = "default_true")]
    pub stagger_enabled: bool,
    #[serde(default)]
    pub pull_to_post: bool,
    #[serde(default)]
    pub banter_level: BanterLevel,
    #[serde(
        default = "default_concurrency",
        deserialize_with = "deserialize_concurrency"
    )]
    pub concurrency: u32,
    #[serde(default = "default_user_display_name")]
    pub user_display_name: String,
}

fn default_post_prompt() -> String {
    DEFAULT_POST_PROMPT.to_owned()
}

fn default_comment_prompt() -> String {
    DEFAULT_COMMENT_PROMPT.to_owned()
}

fn default_reply_prompt() -> String {
    DEFAULT_REPLY_PROMPT.to_owned()
}

fn default_outreach_prompt() -> String {
    DEFAULT_OUTREACH_PROMPT.to_owned()
}

fn default_true() -> bool {
    true
}

fn default_concurrency() -> u32 {
    DEFAULT_CONCURRENCY
}

fn default_user_display_name() -> String {
    DEFAULT_USER_DISPLAY_NAME.to_owned()
}

fn deserialize_concurrency<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = u32::deserialize(deserializer)?;
    Ok(val.clamp(MIN_CONCURRENCY, MAX_CONCURRENCY))
}

impl Default for MomentSettings {
    fn default() -> Self {
        Self {
            model_preset: None,
            image_tool: None,
            post_prompt: default_post_prompt(),
            comment_prompt: default_comment_prompt(),
            reply_prompt: default_reply_prompt(),
            outreach_prompt: default_outreach_prompt(),
            auto_reply: true,
            stagger_enabled: true,
            pull_to_post: false,
            banter_level: BanterLevel::default(),
            concurrency: DEFAULT_CONCURRENCY,
            user_display_name: default_user_display_name(),
        }
    }
}

impl MomentSettings {
    pub fn sanitize(&mut self) {
        self.concurrency = self.concurrency.clamp(MIN_CONCURRENCY, MAX_CONCURRENCY);
        if self.user_display_name.trim().is_empty() {
            self.user_display_name = DEFAULT_USER_DISPLAY_NAME.to_owned();
        }
        if self
            .image_tool
            .as_ref()
            .is_some_and(|preset| preset.validate().is_err())
        {
            self.image_tool = None;
        }
    }
}
