use rusqlite::{OptionalExtension, Transaction, params};
use uuid::Uuid;

use super::{
    StartedGeneration, Storage,
    asset::prune_unreferenced_assets,
    message::{insert_parts, load_parts, reindex_message_attachments, replace_text_parts},
    now_ms,
};
use crate::{
    asset::Asset,
    domain::{
        GenerationStatus, MessagePart, MessageRole, MessageStatus, SwipeGroupSummary,
        SwipeVariantSummary,
    },
    error::CoreError,
};

#[derive(Clone, Debug)]
pub struct EditUserMessageParams<'a> {
    pub conversation_id: &'a str,
    pub user_message_id: &'a str,
    pub new_text: &'a str,
    pub retained_asset_ids: &'a [String],
    pub new_assets: &'a [Asset],
    pub regenerate: bool,
    pub provider: &'a str,
}

impl Storage {
    #[cfg(test)]
    pub fn truncate_conversation_after(
        &self,
        conversation_id: &str,
        target_message_id: &str,
    ) -> Result<(), CoreError> {
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let position: i64 = transaction
            .query_row(
                "SELECT position FROM messages WHERE id = ?1 AND conversation_id = ?2",
                params![target_message_id, conversation_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| CoreError::invalid_input("Target message does not exist."))?;

        let asset_ids = truncate_messages_internal(&transaction, conversation_id, position, false)?;
        let unreferenced = prune_unreferenced_assets(&transaction, &asset_ids)?;
        transaction.execute(
            "UPDATE conversations SET updated_at_ms = ?2, last_activity_at_ms = ?2 WHERE id = ?1",
            params![conversation_id, now],
        )?;
        transaction.commit()?;
        for path in unreferenced {
            let _ = self.asset_store.delete_file(&path);
        }
        Ok(())
    }

    pub fn delete_message_and_subsequent(
        &self,
        conversation_id: &str,
        target_message_id: &str,
    ) -> Result<(), CoreError> {
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let position: i64 = transaction
            .query_row(
                "SELECT position FROM messages WHERE id = ?1 AND conversation_id = ?2",
                params![target_message_id, conversation_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| CoreError::invalid_input("Target message does not exist."))?;

        let asset_ids = truncate_messages_internal(&transaction, conversation_id, position, true)?;
        let unreferenced = prune_unreferenced_assets(&transaction, &asset_ids)?;
        transaction.execute(
            "UPDATE conversations SET updated_at_ms = ?2, last_activity_at_ms = ?2 WHERE id = ?1",
            params![conversation_id, now],
        )?;
        transaction.commit()?;
        for path in unreferenced {
            let _ = self.asset_store.delete_file(&path);
        }
        Ok(())
    }

    pub fn edit_user_message_stage_a(
        &self,
        params: EditUserMessageParams<'_>,
    ) -> Result<Option<StartedGeneration>, CoreError> {
        let trimmed_text = params.new_text.trim();
        if trimmed_text.is_empty()
            && params.retained_asset_ids.is_empty()
            && params.new_assets.is_empty()
        {
            return Err(CoreError::invalid_input("Message cannot be empty."));
        }
        let conversation_id = params.conversation_id;
        let user_message_id = params.user_message_id;
        let new_assets = params.new_assets;
        let retained_asset_ids = params.retained_asset_ids;
        let regenerate = params.regenerate;
        let provider = params.provider;

        let now = now_ms()?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;

        let (position, role): (i64, String) = transaction
            .query_row(
                "SELECT position, role FROM messages WHERE id = ?1 AND conversation_id = ?2",
                params![user_message_id, conversation_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| {
                CoreError::invalid_input("User message does not exist in conversation.")
            })?;

        if role != MessageRole::User.as_str() {
            return Err(CoreError::invalid_input(
                "Only user messages can be edited.",
            ));
        }

        for asset in new_assets {
            transaction.execute(
                "INSERT OR IGNORE INTO assets(
                   id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    asset.id,
                    asset.mime_type,
                    asset.byte_size as i64,
                    asset.width as i64,
                    asset.height as i64,
                    asset.sha256,
                    asset.relative_path,
                    asset.original_file_name,
                    asset.created_at_ms,
                ],
            )?;
        }

        let mut candidate_asset_ids = Vec::new();
        {
            let mut statement = transaction.prepare(
                "SELECT DISTINCT attachment_id FROM message_attachments WHERE message_id = ?1",
            )?;
            candidate_asset_ids.extend(
                statement
                    .query_map([user_message_id], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?,
            );
        }

        let downstream_asset_ids =
            truncate_messages_internal(&transaction, conversation_id, position, false)?;
        candidate_asset_ids.extend(downstream_asset_ids);

        transaction.execute(
            "DELETE FROM generations WHERE conversation_id = ?1 AND user_message_id = ?2",
            params![conversation_id, user_message_id],
        )?;

        let mut new_parts = Vec::new();
        if !trimmed_text.is_empty() {
            new_parts.push(MessagePart::Text {
                text: trimmed_text.to_owned(),
            });
        }
        for asset_id in retained_asset_ids {
            let asset: Option<Asset> = transaction
                .query_row(
                    "SELECT id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms, origin
                     FROM assets WHERE id = ?1",
                    [asset_id],
                    |row| {
                        let byte_size: i64 = row.get(2)?;
                        let width: i64 = row.get(3)?;
                        let height: i64 = row.get(4)?;
                        let origin_str: String = row.get(9)?;
                        let origin = match origin_str.as_str() {
                            "generated" => crate::asset::AssetOrigin::Generated,
                            _ => crate::asset::AssetOrigin::Upload,
                        };
                        Ok(Asset {
                            id: row.get(0)?,
                            mime_type: row.get(1)?,
                            byte_size: byte_size as u64,
                            width: width as u32,
                            height: height as u32,
                            sha256: row.get(5)?,
                            relative_path: row.get(6)?,
                            original_file_name: row.get(7)?,
                            created_at_ms: row.get(8)?,
                            origin,
                        })
                    },
                )
                .optional()?;
            let asset = asset.ok_or_else(|| {
                CoreError::invalid_input(format!("Retained asset not found: {asset_id}"))
            })?;
            new_parts.push(MessagePart::Image {
                attachment_id: asset.id,
                reference: asset.relative_path,
                mime_type: asset.mime_type,
                width: Some(asset.width),
                height: Some(asset.height),
            });
        }
        for asset in new_assets {
            new_parts.push(MessagePart::Image {
                attachment_id: asset.id.clone(),
                reference: asset.relative_path.clone(),
                mime_type: asset.mime_type.clone(),
                width: Some(asset.width),
                height: Some(asset.height),
            });
        }

        transaction.execute(
            "DELETE FROM message_parts WHERE message_id = ?1",
            [user_message_id],
        )?;
        insert_parts(&transaction, user_message_id, &new_parts)?;
        reindex_message_attachments(&transaction, user_message_id, conversation_id, &new_parts)?;
        super::search::index_user_message_parts(
            &transaction,
            conversation_id,
            user_message_id,
            &new_parts,
        )?;

        let started = if regenerate {
            let new_generation_id = Uuid::new_v4().to_string();
            let assistant_message_id = Uuid::new_v4().to_string();
            transaction.execute(
                "UPDATE messages SET generation_id = ?2 WHERE id = ?1",
                params![user_message_id, new_generation_id],
            )?;
            transaction.execute(
                "INSERT INTO messages(
                   id, conversation_id, generation_id, role, status, position, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    assistant_message_id,
                    conversation_id,
                    new_generation_id,
                    MessageRole::Assistant.as_str(),
                    MessageStatus::Generating.as_str(),
                    position + 1,
                    now
                ],
            )?;
            transaction.execute(
                "INSERT INTO generations(
                   id, conversation_id, user_message_id, assistant_message_id,
                   provider, status, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![
                    new_generation_id,
                    conversation_id,
                    user_message_id,
                    assistant_message_id,
                    provider,
                    GenerationStatus::Generating.as_str(),
                    now
                ],
            )?;
            Some(StartedGeneration {
                generation_id: new_generation_id,
                assistant_message_id,
                user_message_id: Some(user_message_id.to_owned()),
                preserved_prior_variant: false,
            })
        } else {
            transaction.execute(
                "UPDATE messages SET generation_id = NULL WHERE id = ?1",
                [user_message_id],
            )?;
            None
        };

        let unreferenced = prune_unreferenced_assets(&transaction, &candidate_asset_ids)?;
        transaction.execute(
            "UPDATE conversations SET updated_at_ms = ?2, last_activity_at_ms = ?2 WHERE id = ?1",
            params![conversation_id, now],
        )?;
        transaction.commit()?;

        for path in unreferenced {
            let _ = self.asset_store.delete_file(&path);
        }
        Ok(started)
    }

    /// Rewrites the visible text of a complete assistant reply in place.
    /// Downstream messages stay; only results derived from the old text of
    /// this message (provider replay payload, suggestions) are discarded.
    pub fn edit_assistant_message(
        &self,
        conversation_id: &str,
        assistant_message_id: &str,
        new_text: &str,
    ) -> Result<(), CoreError> {
        if new_text.trim().is_empty() {
            return Err(CoreError::invalid_input("Message cannot be empty."));
        }
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;

        let (role, status): (String, String) = transaction
            .query_row(
                "SELECT role, status FROM messages WHERE id = ?1 AND conversation_id = ?2",
                params![assistant_message_id, conversation_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| CoreError::invalid_input("Assistant message does not exist."))?;
        if role != MessageRole::Assistant.as_str() {
            return Err(CoreError::invalid_input(
                "Only assistant messages can be edited here.",
            ));
        }
        if status != MessageStatus::Complete.as_str() {
            return Err(CoreError::invalid_input(
                "Only complete messages can be edited.",
            ));
        }

        let parts = replace_text_parts(
            &load_parts(&transaction, assistant_message_id)?,
            new_text.to_owned(),
        );
        transaction.execute(
            "DELETE FROM message_parts WHERE message_id = ?1",
            [assistant_message_id],
        )?;
        insert_parts(&transaction, assistant_message_id, &parts)?;
        super::search::index_completed_assistant_message_parts(
            &transaction,
            conversation_id,
            assistant_message_id,
            &parts,
        )?;
        // Native replay payloads embed the original reply text.
        transaction.execute(
            "DELETE FROM provider_continuations WHERE owner_message_id = ?1",
            [assistant_message_id],
        )?;
        transaction.execute(
            "DELETE FROM chat_suggestions WHERE message_id = ?1",
            [assistant_message_id],
        )?;
        transaction.execute(
            "UPDATE conversations SET updated_at_ms = ?2 WHERE id = ?1",
            params![conversation_id, now],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Phase 17 swipe semantics: regenerating a `Complete` assistant message
    /// keeps it as an inactive swipe variant and appends a new active variant
    /// after the group tail (truncating any downstream messages, matching the
    /// causal semantics of every other mutation). Terminal-failure targets are
    /// deleted and replaced instead — a failed variant has no archival value.
    pub fn prepare_regenerate_assistant_stage_a(
        &self,
        conversation_id: &str,
        assistant_message_id: &str,
        provider: &str,
    ) -> Result<StartedGeneration, CoreError> {
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;

        let (position, role, status, variant_group_id): (i64, String, String, Option<String>) =
            transaction
                .query_row(
                    "SELECT position, role, status, variant_group_id FROM messages
                     WHERE id = ?1 AND conversation_id = ?2",
                    params![assistant_message_id, conversation_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()?
                .ok_or_else(|| CoreError::invalid_input("Assistant message does not exist."))?;

        if role != MessageRole::Assistant.as_str() {
            return Err(CoreError::invalid_input(
                "Only assistant messages can be regenerated.",
            ));
        }

        // A failed/interrupted/cancelled target is deleted and replaced (retry
        // semantics); a complete (or generating) target becomes a swipe variant.
        let keep_as_variant = status != MessageStatus::Failed.as_str()
            && status != MessageStatus::Interrupted.as_str()
            && status != MessageStatus::Cancelled.as_str();

        let variant_group_id = match variant_group_id {
            Some(existing) => Some(existing),
            None if keep_as_variant => Some(Uuid::new_v4().to_string()),
            None => None,
        };

        if let Some(group) = &variant_group_id {
            transaction.execute(
                "UPDATE messages SET variant_group_id = ?2 WHERE id = ?1 AND variant_group_id IS NULL",
                params![assistant_message_id, group],
            )?;
        }

        let group_start: Option<i64> = variant_group_id
            .as_deref()
            .map(|group| {
                transaction.query_row(
                    "SELECT MIN(position) FROM messages
                     WHERE conversation_id = ?1 AND variant_group_id = ?2",
                    params![conversation_id, group],
                    |row| row.get(0),
                )
            })
            .transpose()?;

        // Trigger and continue generations own the assistant message without a
        // user turn (NULL user_message_id); only a send/edit/regenerate row names it.
        let user_message_id: Option<String> = match transaction
            .query_row(
                "SELECT user_message_id FROM generations
                 WHERE assistant_message_id = ?1 AND user_message_id IS NOT NULL",
                [assistant_message_id],
                |row| row.get(0),
            )
            .optional()?
        {
            Some(id) => Some(id),
            None => {
                let fallback_position = group_start.unwrap_or(position) - 1;
                transaction
                    .query_row(
                        "SELECT id FROM messages
                         WHERE conversation_id = ?1 AND position = ?2 AND role = 'user'",
                        params![conversation_id, fallback_position],
                        |row| row.get(0),
                    )
                    .optional()?
            }
        };

        let user_message_id = user_message_id.ok_or_else(|| {
            CoreError::invalid_input("Preceding user message not found for regeneration.")
        })?;

        let user_role: String = transaction.query_row(
            "SELECT role FROM messages WHERE id = ?1 AND conversation_id = ?2",
            params![user_message_id, conversation_id],
            |row| row.get(0),
        )?;
        if user_role != MessageRole::User.as_str() {
            return Err(CoreError::invalid_input(
                "Preceding message is not a user message.",
            ));
        }

        let user_position: i64 = transaction.query_row(
            "SELECT position FROM messages WHERE id = ?1",
            [&user_message_id],
            |row| row.get(0),
        )?;

        // Truncation boundary: keep the whole group for swipe semantics, delete
        // the failed target itself for retry semantics.
        let (threshold, inclusive) = if keep_as_variant {
            let group_tail = variant_group_id
                .as_deref()
                .map(|group| {
                    transaction.query_row(
                        "SELECT MAX(position) FROM messages
                         WHERE conversation_id = ?1 AND variant_group_id = ?2",
                        params![conversation_id, group],
                        |row| row.get::<_, i64>(0),
                    )
                })
                .transpose()?
                .unwrap_or(position);
            (group_tail, false)
        } else {
            (position, true)
        };

        let asset_ids =
            truncate_messages_internal(&transaction, conversation_id, threshold, inclusive)?;

        // Recompute the surviving group state after truncation.
        let surviving_group = match &variant_group_id {
            Some(group) => {
                let (count, max_position): (i64, i64) = transaction.query_row(
                    "SELECT COUNT(*), COALESCE(MAX(position), -1) FROM messages
                     WHERE conversation_id = ?1 AND variant_group_id = ?2",
                    params![conversation_id, group],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                if count == 0 {
                    None
                } else {
                    Some((group.clone(), max_position))
                }
            }
            None => None,
        };

        let (new_group_id, new_position) = match &surviving_group {
            Some((group, group_tail)) => {
                // Deactivate every surviving member; the new variant is the
                // single visible reply for this turn.
                let member_ids = {
                    let mut statement = transaction.prepare(
                        "SELECT id FROM messages WHERE conversation_id = ?1 AND variant_group_id = ?2",
                    )?;
                    statement
                        .query_map(params![conversation_id, group], |row| {
                            row.get::<_, String>(0)
                        })?
                        .collect::<Result<Vec<_>, _>>()?
                };
                for member_id in member_ids {
                    super::search::delete_message_search_doc(&transaction, &member_id)?;
                }
                transaction.execute(
                    "UPDATE messages SET variant_active = 0
                     WHERE conversation_id = ?1 AND variant_group_id = ?2",
                    params![conversation_id, group],
                )?;
                (Some(group.clone()), group_tail + 1)
            }
            None => (None, user_position + 1),
        };

        let new_generation_id = Uuid::new_v4().to_string();
        let new_assistant_message_id = Uuid::new_v4().to_string();

        transaction.execute(
            "UPDATE messages SET generation_id = ?2 WHERE id = ?1",
            params![user_message_id, new_generation_id],
        )?;
        transaction.execute(
            "INSERT INTO messages(
               id, conversation_id, generation_id, role, status, position, created_at_ms,
               variant_group_id, variant_active
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1)",
            params![
                new_assistant_message_id,
                conversation_id,
                new_generation_id,
                MessageRole::Assistant.as_str(),
                MessageStatus::Generating.as_str(),
                new_position,
                now,
                new_group_id
            ],
        )?;
        transaction.execute(
            "INSERT INTO generations(
               id, conversation_id, user_message_id, assistant_message_id, kind,
               provider, status, created_at_ms, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, 'normal', ?5, ?6, ?7, ?7)",
            params![
                new_generation_id,
                conversation_id,
                user_message_id,
                new_assistant_message_id,
                provider,
                GenerationStatus::Generating.as_str(),
                now
            ],
        )?;

        // The archived variant is no longer part of the visible transcript and
        // must not stay searchable.
        if keep_as_variant {
            super::search::delete_message_search_doc(&transaction, assistant_message_id)?;
        }

        let unreferenced = prune_unreferenced_assets(&transaction, &asset_ids)?;
        transaction.execute(
            "UPDATE conversations SET updated_at_ms = ?2, last_activity_at_ms = ?2 WHERE id = ?1",
            params![conversation_id, now],
        )?;
        transaction.commit()?;

        for path in unreferenced {
            let _ = self.asset_store.delete_file(&path);
        }

        Ok(StartedGeneration {
            generation_id: new_generation_id,
            assistant_message_id: new_assistant_message_id,
            user_message_id: Some(user_message_id),
            preserved_prior_variant: keep_as_variant,
        })
    }

    /// Switches the visible variant of a swipe group without touching anything
    /// else: no truncation, no downstream mutation (SillyTavern browsing
    /// semantics — the visible transcript is the context truth). Search docs
    /// follow the active flag.
    pub fn select_variant(&self, conversation_id: &str, message_id: &str) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;

        let (role, status, group): (String, String, Option<String>) = transaction
            .query_row(
                "SELECT role, status, variant_group_id FROM messages
                 WHERE id = ?1 AND conversation_id = ?2",
                params![message_id, conversation_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| CoreError::invalid_input("Message does not exist."))?;

        if role != MessageRole::Assistant.as_str() {
            return Err(CoreError::invalid_input(
                "Only assistant messages can switch swipe variants.",
            ));
        }
        if status != MessageStatus::Complete.as_str() {
            return Err(CoreError::invalid_input(
                "Only completed assistant messages can switch swipe variants.",
            ));
        }
        let group = group
            .ok_or_else(|| CoreError::invalid_input("Message is not part of a swipe group."))?;

        let previous_active: Option<(String, String)> = transaction
            .query_row(
                "SELECT id, status FROM messages
                 WHERE conversation_id = ?1 AND variant_group_id = ?2
                   AND variant_active = 1 AND id != ?3",
                params![conversation_id, group, message_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;

        transaction.execute(
            "UPDATE messages SET variant_active = 0
             WHERE conversation_id = ?1 AND variant_group_id = ?2",
            params![conversation_id, group],
        )?;
        transaction.execute(
            "UPDATE messages SET variant_active = 1 WHERE id = ?1",
            [message_id],
        )?;

        // Swap search visibility: the previously active variant leaves the
        // index, the newly visible one enters it (complete messages only).
        if let Some((previous_id, _)) = previous_active {
            super::search::delete_message_search_doc(&transaction, &previous_id)?;
        }
        let parts = super::message::load_parts(&transaction, message_id)?;
        super::search::index_completed_assistant_message_parts(
            &transaction,
            conversation_id,
            message_id,
            &parts,
        )?;

        transaction.commit()?;
        Ok(())
    }

    /// Phase 17: lists every swipe group of the conversation with all its
    /// variants (visible and archived), ordered by position within each group.
    /// Groups are returned in transcript order.
    pub fn list_swipe_groups(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<SwipeGroupSummary>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT variant_group_id, id, variant_active, status, created_at_ms
             FROM messages
             WHERE conversation_id = ?1 AND variant_group_id IS NOT NULL
             ORDER BY position ASC",
        )?;
        let rows = statement
            .query_map([conversation_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut groups: Vec<SwipeGroupSummary> = Vec::new();
        let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for (group_id, id, active, status, created_at_ms) in rows {
            let status = MessageStatus::parse(&status)
                .ok_or_else(|| CoreError::storage(format!("unknown message status for {id}")))?;
            let entry = index
                .entry(group_id.clone())
                .or_insert_with(|| groups.len());
            if *entry == groups.len() {
                groups.push(SwipeGroupSummary {
                    group_id,
                    variants: Vec::new(),
                });
            }
            groups[*entry].variants.push(SwipeVariantSummary {
                id,
                is_active: active != 0,
                status,
                created_at_ms,
            });
        }
        Ok(groups)
    }

    pub fn prepare_retry_generation_stage_a(
        &self,
        conversation_id: &str,
        assistant_message_id: &str,
        provider: &str,
    ) -> Result<StartedGeneration, CoreError> {
        let (role, status): (String, String) = {
            let connection = self.lock()?;
            connection
                .query_row(
                    "SELECT role, status FROM messages WHERE id = ?1 AND conversation_id = ?2",
                    params![assistant_message_id, conversation_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?
                .ok_or_else(|| CoreError::invalid_input("Assistant message does not exist."))?
        };
        if role != MessageRole::Assistant.as_str() {
            return Err(CoreError::invalid_input(
                "Only assistant messages can be retried.",
            ));
        }
        let status = MessageStatus::parse(&status).ok_or_else(|| {
            CoreError::storage(format!("unknown status for {assistant_message_id}"))
        })?;
        match status {
            MessageStatus::Failed | MessageStatus::Interrupted | MessageStatus::Cancelled => {}
            MessageStatus::Complete => {
                return Err(CoreError::invalid_input(
                    "Cannot retry a completed generation. Use regenerate instead.",
                ));
            }
            MessageStatus::Generating => {
                return Err(CoreError::conversation_busy());
            }
        }
        self.prepare_regenerate_assistant_stage_a(conversation_id, assistant_message_id, provider)
    }
}

pub(super) fn truncate_messages_internal(
    transaction: &Transaction<'_>,
    conversation_id: &str,
    threshold_position: i64,
    inclusive: bool,
) -> Result<Vec<String>, CoreError> {
    let op = if inclusive { ">=" } else { ">" };
    let sql_attachments = format!(
        "SELECT DISTINCT message_attachments.attachment_id
         FROM message_attachments
         JOIN messages ON messages.id = message_attachments.message_id
         WHERE messages.conversation_id = ?1 AND messages.position {op} ?2"
    );
    let mut statement = transaction.prepare(&sql_attachments)?;
    let candidate_asset_ids = statement
        .query_map(params![conversation_id, threshold_position], |row| {
            row.get::<_, String>(0)
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(statement);

    let sql_clear_surviving = format!(
        "UPDATE messages SET generation_id = NULL
         WHERE conversation_id = ?1 AND NOT (position {op} ?2)
           AND generation_id IN (
             SELECT id FROM generations WHERE conversation_id = ?1 AND (
               user_message_id IN (SELECT id FROM messages WHERE conversation_id = ?1 AND position {op} ?2)
               OR assistant_message_id IN (SELECT id FROM messages WHERE conversation_id = ?1 AND position {op} ?2)
             )
           )"
    );
    transaction.execute(
        &sql_clear_surviving,
        params![conversation_id, threshold_position],
    )?;

    let sql_gen = format!(
        "DELETE FROM generations WHERE conversation_id = ?1 AND (
           user_message_id IN (SELECT id FROM messages WHERE conversation_id = ?1 AND position {op} ?2)
           OR assistant_message_id IN (SELECT id FROM messages WHERE conversation_id = ?1 AND position {op} ?2)
         )"
    );
    transaction.execute(&sql_gen, params![conversation_id, threshold_position])?;

    let sql_pc = format!(
        "DELETE FROM provider_continuations WHERE owner_message_id IN (
           SELECT id FROM messages WHERE conversation_id = ?1 AND position {op} ?2
         )"
    );
    transaction.execute(&sql_pc, params![conversation_id, threshold_position])?;

    super::search::delete_messages_search_docs_internal(
        transaction,
        conversation_id,
        threshold_position,
        inclusive,
    )?;

    let sql_msg = format!("DELETE FROM messages WHERE conversation_id = ?1 AND position {op} ?2");
    transaction.execute(&sql_msg, params![conversation_id, threshold_position])?;

    // Phase 17 swipe healing: a truncation can delete the active member of a
    // partially surviving variant group. Re-activate the highest-position
    // remaining member of every headless group so the visible transcript never
    // loses a reply slot entirely, and restore search visibility for healed
    // complete variants.
    let healed: Vec<(String, String)> = {
        let mut statement = transaction.prepare(
            "SELECT m.id, m.status FROM messages m
             WHERE m.conversation_id = ?1
               AND m.variant_group_id IS NOT NULL
               AND m.variant_active = 0
               AND m.position = (
                 SELECT MAX(m2.position) FROM messages m2
                 WHERE m2.conversation_id = m.conversation_id
                   AND m2.variant_group_id = m.variant_group_id
               )
               AND NOT EXISTS (
                 SELECT 1 FROM messages m3
                 WHERE m3.conversation_id = m.conversation_id
                   AND m3.variant_group_id = m.variant_group_id
                   AND m3.variant_active = 1
               )",
        )?;
        let rows = statement.query_map([conversation_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for (healed_id, _) in &healed {
        transaction.execute(
            "UPDATE messages SET variant_active = 1 WHERE id = ?1",
            [healed_id],
        )?;
    }
    for (healed_id, healed_status) in &healed {
        if healed_status == MessageStatus::Complete.as_str() {
            let parts = super::message::load_parts(transaction, healed_id)?;
            super::search::index_completed_assistant_message_parts(
                transaction,
                conversation_id,
                healed_id,
                &parts,
            )?;
        }
    }

    Ok(candidate_asset_ids)
}

#[cfg(test)]
mod regression_search {
    use super::*;
    #[test]
    fn regression_retry_removes_healed_variant_from_search() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();
        let conv = storage.create_conversation("test").unwrap();
        let first = storage
            .start_generation(&conv.id, "hello", &[], "mock")
            .unwrap();
        storage
            .finish_generation(
                &first.generation_id,
                &first.assistant_message_id,
                GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "archiveduniquetext".into(),
                }],
                None,
            )
            .unwrap();
        let second = storage
            .prepare_regenerate_assistant_stage_a(&conv.id, &first.assistant_message_id, "mock")
            .unwrap();
        storage
            .finish_generation(
                &second.generation_id,
                &second.assistant_message_id,
                GenerationStatus::Failed,
                &[],
                None,
            )
            .unwrap();
        let third = storage
            .prepare_retry_generation_stage_a(&conv.id, &second.assistant_message_id, "mock")
            .unwrap();
        storage
            .finish_generation(
                &third.generation_id,
                &third.assistant_message_id,
                GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "current reply".into(),
                }],
                None,
            )
            .unwrap();
        assert!(
            !storage
                .load_messages(&conv.id)
                .unwrap()
                .iter()
                .any(|m| m.id == first.assistant_message_id)
        );
        assert!(
            storage
                .search("archiveduniquetext", None)
                .unwrap()
                .is_empty(),
            "inactive variant remains searchable after retry"
        );
    }
}
