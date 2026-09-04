use super::{core::KeveraCore, providers::RequestHeader};
use crate::error::CoreError;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelTask {
    Chat,
    Title,
    Suggestions,
    SceneState,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelTaskSettings {
    pub task: ModelTask,
    pub model_id: Option<String>,
    pub prompt: String,
}
#[derive(Clone, Debug)]
pub struct ModelTaskRequest {
    pub task: ModelTask,
    pub conversation_id: String,
    pub anchor_message_id: String,
    pub request_id: String,
    pub model_id: String,
    pub credential_target: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatSuggestions {
    pub anchor_message_id: String,
    pub suggestions: Vec<String>,
    pub status: String,
}

pub fn default_task_prompt(task: ModelTask) -> String {
    crate::generation::model_tasks::default_task_prompt(task)
}

impl KeveraCore {
    pub fn get_model_task_settings(&self, task: ModelTask) -> Result<ModelTaskSettings, CoreError> {
        self.inner.get_model_task_settings(task)
    }
    pub fn save_model_task_settings(&self, settings: ModelTaskSettings) -> Result<(), CoreError> {
        self.inner.save_model_task_settings(settings)
    }
    pub fn cancel_model_task(&self, request_id: String) -> Result<(), CoreError> {
        self.inner.cancel_model_task(request_id)
    }
    pub fn load_chat_suggestions(
        &self,
        conversation_id: String,
    ) -> Result<ChatSuggestions, CoreError> {
        self.inner.load_chat_suggestions(conversation_id)
    }
    pub async fn run_model_task(
        &self,
        request: ModelTaskRequest,
        api_key: String,
        headers: Vec<RequestHeader>,
    ) -> Result<(), CoreError> {
        self.inner.run_model_task(request, api_key, headers).await
    }
}
