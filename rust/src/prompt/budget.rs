use super::{
    PromptAssembler, PromptAssembly, PromptConfiguration, PromptInspectionEntry, PromptSource,
};
use crate::{
    context_projection::ProjectedConversation,
    error::CoreError,
    prompt::estimator::estimate_canonical_message_tokens,
    provider::{CanonicalMessage, CanonicalMessageRole},
};

/// The turn-specific inputs that stay fixed while history is trimmed.
pub(crate) struct PromptTurn<'a> {
    pub current_user_input: &'a str,
    pub current_user_message_id: Option<&'a str>,
    pub mandatory_history_message_id: Option<&'a str>,
    pub trigger_text: &'a str,
    pub control_instruction: Option<&'a str>,
}

impl PromptTurn<'_> {
    fn assemble(
        &self,
        configuration: &PromptConfiguration,
        messages: Vec<CanonicalMessage>,
    ) -> Result<PromptAssembly, CoreError> {
        PromptAssembler::assemble(
            configuration,
            ProjectedConversation { messages },
            self.current_user_input,
            Some(self.trigger_text),
            self.control_instruction,
        )
    }
}

pub(crate) fn assembly_tokens(assembly: &PromptAssembly) -> u64 {
    assembly
        .messages
        .iter()
        .map(estimate_canonical_message_tokens)
        .sum()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PromptBudgetSpec {
    pub context_window_tokens: u64,
    pub response_reserve_tokens: u64,
}

impl PromptBudgetSpec {
    pub(crate) fn check_request(
        &self,
        request: &crate::provider::CanonicalGenerationRequest,
    ) -> Result<(), CoreError> {
        let tokens = request
            .messages
            .iter()
            .map(estimate_canonical_message_tokens)
            .sum::<u64>()
            .saturating_add(super::estimator::estimate_tool_definitions_tokens(
                &request.tool_definitions,
            ));
        let reserve = self.response_reserve_tokens.max(
            request
                .sampling
                .as_ref()
                .and_then(|s| s.max_output_tokens)
                .unwrap_or(0),
        );
        if tokens.saturating_add(reserve) > self.context_window_tokens {
            return Err(CoreError::prompt_budget_exceeded(format!(
                "Request {tokens} + reserve {} exceeds context window {}",
                reserve, self.context_window_tokens
            )));
        }
        Ok(())
    }

    pub(crate) fn validate(&self) -> Result<(), CoreError> {
        if self.context_window_tokens == 0 || self.response_reserve_tokens == 0 {
            return Err(CoreError::invalid_input(
                "Context window and response reserve must both be greater than 0.",
            ));
        }
        if self.response_reserve_tokens >= self.context_window_tokens {
            return Err(CoreError::invalid_input(
                "Response reserve tokens must be less than context window tokens.",
            ));
        }
        Ok(())
    }

    /// Assembles the prompt with as much recent history as fits, dropping the
    /// oldest messages first. The current turn is never dropped.
    pub(crate) fn fit(
        &self,
        configuration: &PromptConfiguration,
        projected: ProjectedConversation,
        turn: &PromptTurn<'_>,
        tool_tokens: u64,
        summary_pending: bool,
    ) -> Result<PromptAssembly, CoreError> {
        let (mandatory_tokens, history_messages, current_turn_msg) =
            split_mandatory_turn(configuration, projected.messages, turn)?;
        let total_needed = self
            .response_reserve_tokens
            .saturating_add(mandatory_tokens)
            .saturating_add(tool_tokens);
        if self.context_window_tokens < total_needed {
            return Err(CoreError::prompt_budget_exceeded(format!(
                "Context window {} < mandatory {} + tools {} + reserve {}",
                self.context_window_tokens,
                mandatory_tokens,
                tool_tokens,
                self.response_reserve_tokens
            )));
        }
        let remaining = self.context_window_tokens - total_needed;
        let BudgetedHistory {
            mut kept,
            mut dropped_message_count,
            mut dropped_estimated_tokens,
        } = select_history_within_budget(&history_messages, remaining);
        let mut assembly = loop {
            let mut final_messages = kept.clone();
            if let Some(current_msg) = &current_turn_msg {
                final_messages.push(current_msg.clone());
            }
            let candidate = turn.assemble(configuration, final_messages)?;
            let candidate_tokens = assembly_tokens(&candidate).saturating_add(tool_tokens);
            if candidate_tokens.saturating_add(self.response_reserve_tokens)
                <= self.context_window_tokens
            {
                break candidate;
            }
            if kept.is_empty() {
                return Err(CoreError::prompt_budget_exceeded(format!(
                    "Assembled prompt {candidate_tokens} + reserve {} exceeds context window {}",
                    self.response_reserve_tokens, self.context_window_tokens
                )));
            }
            let removed = kept.remove(0);
            dropped_message_count += 1;
            dropped_estimated_tokens = dropped_estimated_tokens
                .saturating_add(estimate_canonical_message_tokens(&removed));
        };
        if dropped_message_count > 0 {
            // Surface the truncation boundary in the inspection list:
            // right before the oldest kept history entry (or, when all
            // history was dropped, before the current user input).
            let entry = PromptInspectionEntry {
                role: CanonicalMessageRole::System,
                source: PromptSource::HistoryTruncation {
                    dropped_message_count: dropped_message_count as u32,
                    dropped_estimated_tokens,
                },
                content: String::new(),
            };
            let insert_at = assembly
                .inspection
                .iter()
                .position(|candidate| matches!(candidate.source, PromptSource::Conversation { .. }))
                .or_else(|| {
                    assembly
                        .inspection
                        .iter()
                        .position(|candidate| matches!(candidate.source, PromptSource::CurrentUser))
                })
                .unwrap_or(assembly.inspection.len());
            assembly.inspection.insert(insert_at, entry);
            if summary_pending {
                assembly.inspection.insert(
                    insert_at,
                    PromptInspectionEntry {
                        role: CanonicalMessageRole::System,
                        source: PromptSource::ContextSummaryPending,
                        content: String::new(),
                    },
                );
            }
        }
        Ok(assembly)
    }
}

/// Splits off the message that belongs to the current turn, which the budget
/// must always keep, and returns the tokens of the prompt assembled with only it.
pub(crate) fn split_mandatory_turn(
    configuration: &PromptConfiguration,
    mut history: Vec<CanonicalMessage>,
    turn: &PromptTurn<'_>,
) -> Result<(u64, Vec<CanonicalMessage>, Option<CanonicalMessage>), CoreError> {
    let take_id = |history: &mut Vec<CanonicalMessage>, target_id: &str| {
        history
            .iter()
            .position(|message| message.source_message_id.as_deref() == Some(target_id))
            .map(|position| history.remove(position))
    };
    let take_trailing_user = |history: &mut Vec<CanonicalMessage>| {
        if history.last().map(|m| m.role) == Some(CanonicalMessageRole::User) {
            history.pop()
        } else {
            None
        }
    };
    let current_msg = if let Some(target_id) = turn.mandatory_history_message_id {
        take_id(&mut history, target_id)
    } else if !turn.current_user_input.trim().is_empty() {
        None
    } else if let Some(target_id) = turn.current_user_message_id {
        take_id(&mut history, target_id).or_else(|| take_trailing_user(&mut history))
    } else {
        take_trailing_user(&mut history)
    };
    // Assemble the exact mandatory prompt instead of maintaining a second,
    // approximate copy of layout, trigger, label, and placement semantics.
    let mandatory =
        assembly_tokens(&turn.assemble(configuration, current_msg.iter().cloned().collect())?);
    Ok((mandatory, history, current_msg))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BudgetedHistory {
    pub kept: Vec<CanonicalMessage>,
    pub dropped_message_count: usize,
    pub dropped_estimated_tokens: u64,
}

/// Select a chronological slice of messages that fits within `remaining_tokens`,
/// packing from newest to oldest. Oldest messages that exceed the budget are dropped.
pub(crate) fn select_history_within_budget(
    history: &[CanonicalMessage],
    remaining_tokens: u64,
) -> BudgetedHistory {
    let mut accumulated = 0u64;
    let mut kept_rev = Vec::new();
    let mut dropped_count = 0usize;
    let mut dropped_tokens = 0u64;

    let mut can_afford = true;
    for message in history.iter().rev() {
        let msg_tokens = estimate_canonical_message_tokens(message);
        if can_afford && accumulated.saturating_add(msg_tokens) <= remaining_tokens {
            accumulated = accumulated.saturating_add(msg_tokens);
            kept_rev.push(message.clone());
        } else {
            can_afford = false;
            dropped_count += 1;
            dropped_tokens = dropped_tokens.saturating_add(msg_tokens);
        }
    }

    kept_rev.reverse();
    BudgetedHistory {
        kept: kept_rev,
        dropped_message_count: dropped_count,
        dropped_estimated_tokens: dropped_tokens,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{CanonicalMessagePart, CanonicalMessageRole};

    fn make_msg(id: &str, text: &str) -> CanonicalMessage {
        CanonicalMessage {
            name: None,
            source_message_id: Some(id.to_owned()),
            role: CanonicalMessageRole::User,
            parts: vec![CanonicalMessagePart::Text(text.to_owned())],
        }
    }

    #[test]
    fn empty_history_keeps_nothing_and_drops_zero() {
        let res = select_history_within_budget(&[], 1000);
        assert!(res.kept.is_empty());
        assert_eq!(res.dropped_message_count, 0);
        assert_eq!(res.dropped_estimated_tokens, 0);
    }

    #[test]
    fn history_fits_entirely_when_budget_generous() {
        let msgs = vec![
            make_msg("m1", "hello"),
            make_msg("m2", "world"),
            make_msg("m3", "test"),
        ];
        let res = select_history_within_budget(&msgs, 1000);
        assert_eq!(res.kept.len(), 3);
        assert_eq!(res.kept[0].source_message_id.as_deref(), Some("m1"));
        assert_eq!(res.kept[2].source_message_id.as_deref(), Some("m3"));
        assert_eq!(res.dropped_message_count, 0);
        assert_eq!(res.dropped_estimated_tokens, 0);
    }

    #[test]
    fn oldest_messages_dropped_first() {
        // Each message: "1234" (4 chars = 1 token + 4 overhead = 5 tokens)
        let m1 = make_msg("m1", "1234");
        let m2 = make_msg("m2", "1234");
        let m3 = make_msg("m3", "1234");
        let msgs = vec![m1, m2, m3];

        // Budget for only 2 messages (10 tokens)
        let res = select_history_within_budget(&msgs, 10);
        assert_eq!(res.kept.len(), 2);
        assert_eq!(res.kept[0].source_message_id.as_deref(), Some("m2"));
        assert_eq!(res.kept[1].source_message_id.as_deref(), Some("m3"));
        assert_eq!(res.dropped_message_count, 1);
        assert_eq!(res.dropped_estimated_tokens, 5);
    }

    #[test]
    fn zero_remaining_budget_drops_all_history() {
        let msgs = vec![make_msg("m1", "hello"), make_msg("m2", "world")];
        let res = select_history_within_budget(&msgs, 0);
        assert!(res.kept.is_empty());
        assert_eq!(res.dropped_message_count, 2);
        assert!(res.dropped_estimated_tokens > 0);
    }

    #[test]
    fn budget_exceeded_error_has_stable_code() {
        let err = CoreError::prompt_budget_exceeded("context window 100 < required 200");
        assert!(!err.debug_context.is_empty());
        assert_eq!(err.code, "prompt_budget_exceeded");
        assert_eq!(err.kind, crate::error::CoreErrorKind::InvalidInput);
    }

    #[test]
    fn spec_validation_rejects_zero_or_inverted_reserve() {
        let spec_zero = PromptBudgetSpec {
            context_window_tokens: 0,
            response_reserve_tokens: 100,
        };
        assert!(spec_zero.validate().is_err());

        let spec_inverted = PromptBudgetSpec {
            context_window_tokens: 1000,
            response_reserve_tokens: 1000,
        };
        assert!(spec_inverted.validate().is_err());

        let spec_valid = PromptBudgetSpec {
            context_window_tokens: 4096,
            response_reserve_tokens: 1024,
        };
        assert!(spec_valid.validate().is_ok());
    }

    #[test]
    fn mandatory_budget_uses_the_exact_triggered_prompt_projection() {
        let mut configuration = crate::prompt::PromptConfiguration::default();
        configuration
            .custom_modules
            .push(crate::prompt::CustomPromptModule {
                interop: None,
                id: "weather".to_owned(),
                name: "Weather".to_owned(),
                content: "x".repeat(4000),
                enabled: true,
                order: 0,
                role: crate::prompt::PromptModuleRole::System,
                placement: crate::prompt::PromptModulePlacement::Relative,
                injection_depth: 0,
                triggers: vec!["rain".to_owned()],
            });
        let current = crate::provider::CanonicalMessage {
            name: None,
            source_message_id: Some("user-current".to_owned()),
            role: crate::provider::CanonicalMessageRole::User,
            parts: vec![crate::provider::CanonicalMessagePart::Text(
                "clear sky".to_owned(),
            )],
        };

        let (mandatory, history, current) = split_mandatory_turn(
            &configuration,
            vec![current],
            &PromptTurn {
                current_user_input: "",
                current_user_message_id: Some("user-current"),
                mandatory_history_message_id: None,
                trigger_text: "clear sky",
                control_instruction: None,
            },
        )
        .unwrap();
        assert!(history.is_empty());
        let exact = PromptAssembler::assemble(
            &configuration,
            crate::context_projection::ProjectedConversation {
                messages: vec![current.unwrap()],
            },
            "",
            None,
            None,
        )
        .unwrap()
        .messages
        .iter()
        .map(crate::prompt::estimator::estimate_canonical_message_tokens)
        .sum::<u64>();

        assert_eq!(mandatory, exact);
        assert!(mandatory < 100);
    }

    #[test]
    fn continue_budget_keeps_the_target_assistant_as_mandatory_context() {
        let configuration = crate::prompt::PromptConfiguration::default();
        let old = crate::provider::CanonicalMessage {
            name: None,
            source_message_id: Some("old-user".to_owned()),
            role: crate::provider::CanonicalMessageRole::User,
            parts: vec![crate::provider::CanonicalMessagePart::Text(
                "old history".repeat(200),
            )],
        };
        let target = crate::provider::CanonicalMessage {
            name: None,
            source_message_id: Some("assistant-target".to_owned()),
            role: crate::provider::CanonicalMessageRole::Assistant,
            parts: vec![crate::provider::CanonicalMessagePart::Text(
                "unfinished reply".to_owned(),
            )],
        };

        let (_, history, mandatory) = split_mandatory_turn(
            &configuration,
            vec![old.clone(), target.clone()],
            &PromptTurn {
                current_user_input: "",
                current_user_message_id: None,
                mandatory_history_message_id: Some("assistant-target"),
                trigger_text: "old history",
                control_instruction: Some("Continue."),
            },
        )
        .unwrap();

        assert_eq!(history, vec![old]);
        assert_eq!(mandatory, Some(target));
    }
}
