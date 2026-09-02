use rusqlite::params;
use uuid::Uuid;

use super::{Storage, asset::prune_unreferenced_assets, now_ms};
use crate::{
    domain::{Conversation, MessagePart},
    error::CoreError,
};

impl Storage {
    pub fn create_conversation(&self, title: &str) -> Result<Conversation, CoreError> {
        self.create_conversation_with_profile(title, None, None, None)
    }

    pub fn create_conversation_with_profile(
        &self,
        title: &str,
        character_id: Option<&str>,
        persona_id: Option<&str>,
        prompt_preset_id: Option<&str>,
    ) -> Result<Conversation, CoreError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(CoreError::invalid_input(
                "Conversation title cannot be empty.",
            ));
        }
        let connection = self.lock()?;
        if let Some(char_id) = character_id {
            let exists: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
                [char_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::not_found("Character not found."));
            }
        }
        if let Some(p_id) = persona_id {
            let exists: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM personas WHERE id = ?1)",
                [p_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::not_found("Persona not found."));
            }
        }
        let preset_id = match prompt_preset_id {
            Some(id) => {
                let exists: bool = connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM prompt_presets WHERE id = ?1)",
                    [id],
                    |row| row.get(0),
                )?;
                if !exists {
                    return Err(CoreError::not_found("Prompt preset not found."));
                }
                id.to_owned()
            }
            None => connection.query_row(
                "SELECT id FROM prompt_presets WHERE is_default = 1 LIMIT 1",
                [],
                |row| row.get(0),
            )?,
        };
        let now = now_ms()?;
        let conversation = Conversation {
            id: Uuid::new_v4().to_string(),
            title: title.to_owned(),
            created_at_ms: now,
            updated_at_ms: now,
            character_id: character_id.map(str::to_owned),
            persona_id: persona_id.map(str::to_owned),
            prompt_preset_id: preset_id,
        };
        connection.execute(
            "INSERT INTO conversations(id, title, created_at_ms, updated_at_ms, character_id, persona_id, prompt_preset_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                conversation.id,
                conversation.title,
                conversation.created_at_ms,
                conversation.updated_at_ms,
                conversation.character_id,
                conversation.persona_id,
                conversation.prompt_preset_id,
            ],
        )?;
        Ok(conversation)
    }

    pub fn list_conversations(&self) -> Result<Vec<Conversation>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, title, created_at_ms, updated_at_ms, character_id, persona_id, prompt_preset_id
             FROM conversations
             ORDER BY updated_at_ms DESC, created_at_ms DESC, id ASC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Conversation {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at_ms: row.get(2)?,
                updated_at_ms: row.get(3)?,
                character_id: row.get(4)?,
                persona_id: row.get(5)?,
                prompt_preset_id: row.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn update_conversation_profile(
        &self,
        conversation_id: &str,
        character_id: Option<&str>,
        persona_id: Option<&str>,
        prompt_preset_id: &str,
    ) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let conv_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM conversations WHERE id = ?1)",
            [conversation_id],
            |row| row.get(0),
        )?;
        if !conv_exists {
            return Err(CoreError::not_found("Conversation not found."));
        }
        if let Some(char_id) = character_id {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
                [char_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::not_found("Character not found."));
            }
        }
        if let Some(p_id) = persona_id {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM personas WHERE id = ?1)",
                [p_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::not_found("Persona not found."));
            }
        }
        let preset_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM prompt_presets WHERE id = ?1)",
            [prompt_preset_id],
            |row| row.get(0),
        )?;
        if !preset_exists {
            return Err(CoreError::not_found("Prompt preset not found."));
        }
        tx.execute(
            "UPDATE conversations
             SET character_id = ?2, persona_id = ?3, prompt_preset_id = ?4
             WHERE id = ?1",
            params![conversation_id, character_id, persona_id, prompt_preset_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_conversation(&self, conversation_id: &str) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;

        let mut statement = transaction.prepare(
            "SELECT part_json FROM message_parts
             JOIN messages ON messages.id = message_parts.message_id
             WHERE messages.conversation_id = ?1",
        )?;
        let rows = statement.query_map([conversation_id], |row| row.get::<_, String>(0))?;
        let mut asset_ids = Vec::new();
        for row in rows {
            let part_json = row?;
            if let Ok(MessagePart::Image { attachment_id, .. }) =
                serde_json::from_str::<MessagePart>(&part_json)
            {
                asset_ids.push(attachment_id);
            }
        }
        drop(statement);

        let deleted =
            transaction.execute("DELETE FROM conversations WHERE id = ?1", [conversation_id])?;
        if deleted == 0 {
            return Err(CoreError::invalid_input("Conversation does not exist."));
        }

        let unreferenced_paths = prune_unreferenced_assets(&transaction, &asset_ids)?;
        transaction.commit()?;

        for path in unreferenced_paths {
            let _ = self.asset_store.delete_file(&path);
        }

        Ok(())
    }
}
