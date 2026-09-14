use crate::{
    error::CoreError, prompt::estimator::estimate_canonical_message_tokens,
    provider::CanonicalMessage,
};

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
}
