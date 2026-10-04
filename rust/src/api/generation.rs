use super::{conversations::MessageStatusView, core::KeveraCore};
use crate::{
    error::CoreError,
    frb_generated::StreamSink,
    prompt::{PromptInspectionEntry, PromptSource},
    provider::CanonicalMessageRole,
};
use std::sync::Arc;

/// Phase 17: one swipe variant (visible or archived) of a reply slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwipeVariantView {
    pub id: String,
    pub is_active: bool,
    pub status: MessageStatusView,
    pub created_at_ms: i64,
}

/// Phase 17: all swipe variants of one reply slot, ordered oldest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwipeGroupView {
    pub group_id: String,
    pub variants: Vec<SwipeVariantView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptMessageRoleView {
    System,
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptInspectionEntryView {
    pub role: PromptMessageRoleView,
    pub source: String,
    pub source_name: Option<String>,
    pub scene_snapshot_id: Option<String>,
    pub scene_anchor_message_id: Option<String>,
    pub content: String,
    pub estimated_tokens: u64,
    pub dropped_message_count: Option<u32>,
    pub dropped_estimated_tokens: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptInspectionView {
    pub entries: Vec<PromptInspectionEntryView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolStateView {
    Running,
    Completed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerationEvent {
    ContextSummaryFailed {
        generation_id: String,
        error: CoreError,
    },
    Started {
        generation_id: String,
        assistant_message_id: String,
    },
    TextDelta {
        generation_id: String,
        assistant_message_id: String,
        delta: String,
    },
    ReasoningDelta {
        generation_id: String,
        assistant_message_id: String,
        delta: String,
    },
    UsageUpdated {
        generation_id: String,
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        total_tokens: Option<u64>,
    },
    ToolStateUpdated {
        generation_id: String,
        tool_run_id: String,
        tool_name: String,
        status: ToolStateView,
    },
    Completed {
        generation_id: String,
        assistant_message_id: String,
    },
    Cancelled {
        generation_id: String,
        assistant_message_id: String,
    },
    Failed {
        generation_id: String,
        assistant_message_id: String,
        error: CoreError,
        /// Whether this generation reached a durably committed terminal state.
        terminal_persisted: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenerationSnapshot {
    pub terminal_persisted: bool,
    pub revision: u64,
    pub generation_id: String,
    pub conversation_id: String,
    pub assistant_message_id: String,
    pub operation: String,
    pub status: String,
    pub phase: String,
    pub text: String,
    pub reasoning: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    pub tool_run_id: Option<String>,
    pub tool_name: Option<String>,
    pub tool_state: Option<ToolStateView>,
    pub error: Option<CoreError>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerationWatchUpdate {
    Snapshot {
        revision: u64,
        generations: Vec<GenerationSnapshot>,
    },
    Event {
        revision: u64,
        conversation_id: String,
        event: GenerationEvent,
    },
}

impl From<PromptInspectionEntry> for PromptInspectionEntryView {
    fn from(value: PromptInspectionEntry) -> Self {
        let estimated_tokens = crate::prompt::estimator::estimate_text_tokens(&value.content);
        let (
            source,
            source_name,
            scene_snapshot_id,
            scene_anchor_message_id,
            dropped_message_count,
            dropped_estimated_tokens,
        ) = match value.source {
            PromptSource::System => ("system", None, None, None, None, None),
            PromptSource::Character => ("character", None, None, None, None, None),
            PromptSource::Persona => ("persona", None, None, None, None, None),
            PromptSource::Scenario => ("scenario", None, None, None, None, None),
            PromptSource::SceneState {
                snapshot_id,
                anchor_message_id,
            } => (
                "scene_state",
                None,
                snapshot_id,
                anchor_message_id,
                None,
                None,
            ),
            PromptSource::Custom { name } => ("custom", Some(name), None, None, None, None),
            PromptSource::ExampleDialogue => ("example_dialogue", None, None, None, None, None),
            PromptSource::Conversation { message_id } => {
                ("conversation", Some(message_id), None, None, None, None)
            }
            PromptSource::ContextSummaryPending => {
                ("context_summary_pending", None, None, None, None, None)
            }
            PromptSource::ContextSummary {
                through_message_id,
                covered_message_count,
                fingerprint,
            } => (
                "context_summary",
                Some(format!(
                    "{covered_message_count} · {through_message_id} · {fingerprint}"
                )),
                None,
                None,
                None,
                None,
            ),
            PromptSource::CurrentUser => ("current_user", None, None, None, None, None),
            PromptSource::HistoryTruncation {
                dropped_message_count,
                dropped_estimated_tokens,
            } => (
                "history_truncation",
                None,
                None,
                None,
                Some(dropped_message_count),
                Some(dropped_estimated_tokens),
            ),
        };
        Self {
            role: match value.role {
                CanonicalMessageRole::System => PromptMessageRoleView::System,
                CanonicalMessageRole::User => PromptMessageRoleView::User,
                CanonicalMessageRole::Assistant => PromptMessageRoleView::Assistant,
            },
            source: source.to_owned(),
            source_name,
            scene_snapshot_id,
            scene_anchor_message_id,
            content: value.content,
            estimated_tokens,
            dropped_message_count,
            dropped_estimated_tokens,
        }
    }
}

impl KeveraCore {
    pub fn preview_prompt(
        &self,
        conversation_id: String,
        current_user_input: String,
    ) -> Result<PromptInspectionView, CoreError> {
        self.inner
            .inspect_prompt(&conversation_id, &current_user_input)
            .map(|entries| PromptInspectionView {
                entries: entries.into_iter().map(Into::into).collect(),
            })
    }

    pub fn send_message(
        &self,
        conversation_id: String,
        text: String,
        image_paths: Vec<String>,
    ) -> Result<String, CoreError> {
        self.inner.start_generation(
            conversation_id,
            text,
            image_paths,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    pub fn edit_user_message(
        &self,
        conversation_id: String,
        user_message_id: String,
        text: String,
        retained_asset_ids: Vec<String>,
        new_image_paths: Vec<String>,
    ) -> Result<(), CoreError> {
        self.inner.edit_user_message(
            conversation_id,
            user_message_id,
            text,
            retained_asset_ids,
            new_image_paths,
        )
    }

    pub fn edit_user_message_and_regenerate(
        &self,
        conversation_id: String,
        user_message_id: String,
        text: String,
        retained_asset_ids: Vec<String>,
        new_image_paths: Vec<String>,
    ) -> Result<String, CoreError> {
        self.inner.edit_user_message_and_regenerate(
            conversation_id,
            user_message_id,
            text,
            retained_asset_ids,
            new_image_paths,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    pub fn edit_assistant_message(
        &self,
        conversation_id: String,
        assistant_message_id: String,
        text: String,
    ) -> Result<(), CoreError> {
        self.inner
            .edit_assistant_message(conversation_id, assistant_message_id, text)
    }

    pub fn regenerate_assistant(
        &self,
        conversation_id: String,
        assistant_message_id: String,
    ) -> Result<String, CoreError> {
        self.inner.regenerate_assistant(
            conversation_id,
            assistant_message_id,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    pub fn retry_generation(
        &self,
        conversation_id: String,
        assistant_message_id: String,
    ) -> Result<String, CoreError> {
        self.inner.retry_generation(
            conversation_id,
            assistant_message_id,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    /// Phase 17 continue: extends the visible tail assistant message; the
    /// continuation text is appended to the original on completion.
    pub fn continue_generation(
        &self,
        conversation_id: String,
        assistant_message_id: String,
    ) -> Result<String, CoreError> {
        self.inner.continue_generation(
            conversation_id,
            assistant_message_id,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    /// Phase 17 impersonate: streams a draft of the user's next message
    /// (events carry no message id; the draft is a composer-side artifact and
    /// is never persisted).
    pub fn impersonate_next_user_message(
        &self,
        conversation_id: String,
    ) -> Result<String, CoreError> {
        self.inner.impersonate_next_user_message(
            conversation_id,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    /// Phase 17 swipe browsing: switches the visible variant of a swipe group.
    pub fn select_variant(
        &self,
        conversation_id: String,
        message_id: String,
    ) -> Result<(), CoreError> {
        self.inner.select_variant(&conversation_id, &message_id)
    }

    /// Phase 17: lists every swipe group of the conversation (all variants,
    /// visible and archived) so the UI can render variant navigation.
    pub fn list_swipe_groups(
        &self,
        conversation_id: String,
    ) -> Result<Vec<SwipeGroupView>, CoreError> {
        Ok(self
            .inner
            .storage
            .list_swipe_groups(&conversation_id)?
            .into_iter()
            .map(|group| SwipeGroupView {
                group_id: group.group_id,
                variants: group
                    .variants
                    .into_iter()
                    .map(|variant| SwipeVariantView {
                        id: variant.id,
                        is_active: variant.is_active,
                        status: variant.status.into(),
                        created_at_ms: variant.created_at_ms,
                    })
                    .collect(),
            })
            .collect())
    }

    pub fn delete_message_and_subsequent(
        &self,
        conversation_id: String,
        message_id: String,
    ) -> Result<(), CoreError> {
        self.inner
            .delete_message_and_subsequent(&conversation_id, &message_id)
    }

    pub fn create_generation_subscription(&self) -> Result<String, CoreError> {
        self.inner.observations.create_subscription()
    }

    pub fn watch_generations(
        &self,
        subscription_id: String,
        sink: StreamSink<GenerationWatchUpdate>,
    ) -> Result<(), CoreError> {
        self.inner
            .observations
            .watch(subscription_id, sink, self.inner.async_handle())
    }

    pub fn unwatch_generations(&self, subscription_id: String) {
        self.inner.observations.unwatch(&subscription_id);
    }

    pub fn take_completed_generations(&self) -> Vec<GenerationSnapshot> {
        self.inner.observations.take_completed()
    }

    #[flutter_rust_bridge::frb(sync)]
    pub fn take_impersonate_draft(
        &self,
        conversation_id: String,
        generation_id: String,
    ) -> Option<String> {
        self.inner
            .observations
            .take_draft(&conversation_id, &generation_id)
    }

    pub fn cancel_generation(&self, generation_id: String) -> Result<bool, CoreError> {
        self.inner.cancel_generation(&generation_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_inspection_entry_reports_estimated_tokens() {
        let view = PromptInspectionEntryView::from(crate::prompt::PromptInspectionEntry {
            role: CanonicalMessageRole::System,
            source: PromptSource::System,
            content: "你好abcd".to_owned(),
        });
        assert_eq!(view.estimated_tokens, 3);

        let scene_view = PromptInspectionEntryView::from(crate::prompt::PromptInspectionEntry {
            role: CanonicalMessageRole::System,
            source: PromptSource::SceneState {
                snapshot_id: Some("snapshot-1".to_owned()),
                anchor_message_id: Some("message-2".to_owned()),
            },
            content: "scene payload".to_owned(),
        });
        assert_eq!(scene_view.source, "scene_state");
        assert_eq!(scene_view.source_name, None);
        assert_eq!(scene_view.scene_snapshot_id.as_deref(), Some("snapshot-1"));
        assert_eq!(
            scene_view.scene_anchor_message_id.as_deref(),
            Some("message-2")
        );
    }
}
