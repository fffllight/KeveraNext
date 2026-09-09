use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{Storage, message::load_messages};
use crate::{
    domain::Message,
    error::CoreError,
    moments::storage::{load_business_setting, save_business_setting},
};

const ENABLED_KEY: &str = "context_summary.enabled";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ContextSummary {
    pub through_message_id: String,
    pub covered_message_count: usize,
    pub fingerprint: String,
    pub text: String,
}

impl ContextSummary {
    pub(crate) fn new(prefix: &[Message], text: String) -> Result<Self, CoreError> {
        let last = prefix
            .last()
            .ok_or_else(|| CoreError::invalid_input("Empty summary prefix."))?;
        Ok(Self {
            through_message_id: last.id.clone(),
            covered_message_count: prefix.len(),
            fingerprint: fingerprint(prefix)?,
            text,
        })
    }

    pub(crate) fn validates(&self, messages: &[Message]) -> Result<bool, CoreError> {
        let Some(prefix) = messages.get(..self.covered_message_count) else {
            return Ok(false);
        };
        Ok(!self.text.trim().is_empty()
            && prefix
                .last()
                .is_some_and(|m| m.id == self.through_message_id)
            && fingerprint(prefix)? == self.fingerprint)
    }
}

// Length-framed serialization binds order, identity, role, status and all parts,
// including content excluded by ContextProjection. Appending outside the prefix is safe.
pub(super) fn fingerprint(messages: &[Message]) -> Result<String, CoreError> {
    let mut hash = Sha256::new();
    hash.update(b"kevera-context-summary-v1");
    for m in messages {
        let bytes = serde_json::to_vec(&(
            &m.id,
            &m.conversation_id,
            &m.generation_id,
            m.role.as_str(),
            m.status.as_str(),
            &m.parts,
        ))
        .map_err(|e| CoreError::internal(e.to_string()))?;
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn load(conn: &Connection, conversation_id: &str) -> Result<Option<ContextSummary>, CoreError> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT summary_json FROM context_summaries WHERE conversation_id = ?1",
            [conversation_id],
            |r| r.get(0),
        )
        .optional()?;
    raw.map(|s| serde_json::from_str(&s).map_err(|e| CoreError::storage(e.to_string())))
        .transpose()
}

impl Storage {
    pub(crate) fn context_summary_enabled(&self) -> Result<bool, CoreError> {
        Ok(load_business_setting(&*self.lock()?, ENABLED_KEY)?.as_deref() == Some("true"))
    }
    pub(crate) fn set_context_summary_enabled(&self, enabled: bool) -> Result<(), CoreError> {
        save_business_setting(
            &*self.lock()?,
            ENABLED_KEY,
            if enabled { "true" } else { "false" },
        )
    }
    pub(crate) fn summary_transcript(
        &self,
        conversation_id: &str,
    ) -> Result<(Vec<Message>, Option<ContextSummary>), CoreError> {
        let conn = self.lock()?;
        let messages = load_messages(&conn, conversation_id)?;
        let summary =
            load(&conn, conversation_id)?.filter(|s| s.validates(&messages).unwrap_or(false));
        Ok((messages, summary))
    }
    pub(crate) fn commit_context_summary(
        &self,
        conversation_id: &str,
        summary: &ContextSummary,
        previous: Option<&ContextSummary>,
    ) -> Result<(), CoreError> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let messages = load_messages(&tx, conversation_id)?;
        let current =
            load(&tx, conversation_id)?.filter(|s| s.validates(&messages).unwrap_or(false));
        if !summary.validates(&messages)? || current.as_ref() != previous {
            return Err(CoreError::invalid_input(
                "Summary prefix changed; stale result discarded.",
            ));
        }
        let raw = serde_json::to_string(summary).map_err(|e| CoreError::internal(e.to_string()))?;
        tx.execute("INSERT INTO context_summaries(conversation_id, summary_json) VALUES (?1, ?2) ON CONFLICT(conversation_id) DO UPDATE SET summary_json = excluded.summary_json", (conversation_id, raw))?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{GenerationStatus, MessagePart};

    fn setup() -> (tempfile::TempDir, Storage, String, Vec<Message>) {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();
        let id = storage.create_conversation("summary").unwrap().id;
        for n in 0..3 {
            let s = storage
                .start_generation(&id, &format!("user{n}"), &[], "mock")
                .unwrap();
            storage
                .finish_generation(
                    &s.generation_id,
                    &s.assistant_message_id,
                    GenerationStatus::Completed,
                    &[MessagePart::Text {
                        text: format!("reply{n}"),
                    }],
                    None,
                )
                .unwrap();
        }
        let messages = storage.load_messages(&id).unwrap();
        (dir, storage, id, messages)
    }

    #[test]
    fn summary_prefix_identity_rejects_edits_continuation_regeneration_variants_order_and_truncation()
     {
        for mutation in [
            "edit",
            "continue",
            "regenerate",
            "variant",
            "order",
            "truncate",
        ] {
            let (_dir, storage, id, before) = setup();
            let summary = ContextSummary::new(&before[..4], "saved".into()).unwrap();
            storage.commit_context_summary(&id, &summary, None).unwrap();
            let next = ContextSummary::new(&before[..6], "next".into()).unwrap();
            {
                let conn = storage.lock().unwrap();
                match mutation {
                    "edit" | "continue" => {
                        let target = &before[if mutation == "edit" { 0 } else { 1 }].id;
                        conn.execute(
                            "UPDATE message_parts SET part_json = ?1 WHERE message_id = ?2",
                            (
                                serde_json::to_string(&MessagePart::Text {
                                    text: "changed in place".into(),
                                })
                                .unwrap(),
                                target,
                            ),
                        )
                        .unwrap();
                    }
                    "regenerate" => {
                        conn.execute(
                            "UPDATE messages SET generation_id = 'new-generation' WHERE id = ?1",
                            [&before[1].id],
                        )
                        .unwrap();
                    }
                    "variant" => {
                        conn.execute("UPDATE messages SET variant_group_id = 'group', variant_active = 0 WHERE id = ?1", [&before[1].id]).unwrap();
                    }
                    "order" => {
                        conn.execute(
                            "UPDATE messages SET position = 99 WHERE id = ?1",
                            [&before[0].id],
                        )
                        .unwrap();
                        conn.execute(
                            "UPDATE messages SET position = 0 WHERE id = ?1",
                            [&before[1].id],
                        )
                        .unwrap();
                        conn.execute(
                            "UPDATE messages SET position = 1 WHERE id = ?1",
                            [&before[0].id],
                        )
                        .unwrap();
                    }
                    "truncate" => {
                        drop(conn);
                        storage
                            .truncate_conversation_after(&id, &before[1].id)
                            .unwrap();
                    }
                    _ => unreachable!(),
                }
            }
            assert!(
                storage.summary_transcript(&id).unwrap().1.is_none(),
                "{mutation}"
            );
            assert!(
                storage
                    .commit_context_summary(&id, &next, Some(&summary))
                    .is_err(),
                "{mutation}"
            );
        }
    }

    #[test]
    fn summary_commit_checks_previous_identity_and_allows_uncovered_appends() {
        let (_dir, storage, id, messages) = setup();
        let first = ContextSummary::new(&messages[..2], "first".into()).unwrap();
        storage.commit_context_summary(&id, &first, None).unwrap();
        let competing = ContextSummary::new(&messages[..2], "competing".into()).unwrap();
        storage
            .commit_context_summary(&id, &competing, Some(&first))
            .unwrap();
        let extended = ContextSummary::new(&messages[..4], "extended".into()).unwrap();
        assert!(
            storage
                .commit_context_summary(&id, &extended, Some(&first))
                .is_err()
        );
        storage
            .start_generation(&id, "appended outside coverage", &[], "mock")
            .unwrap();
        storage
            .commit_context_summary(&id, &extended, Some(&competing))
            .unwrap();
        assert_eq!(storage.summary_transcript(&id).unwrap().1, Some(extended));
        assert_eq!(
            &storage.load_messages(&id).unwrap()[..messages.len()],
            messages.as_slice()
        );
    }
}
