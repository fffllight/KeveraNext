use super::{replace, snapshot};
use crate::{
    domain::{MessagePart, MessageRole, MessageStatus},
    error::CoreError,
    storage::{
        Storage,
        context_summary::fingerprint,
        message::{insert_parts, load_messages, load_parts},
    },
    tavern::{TavernVariableScope, TavernVariableSnapshot, TavernVariableVersion},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TavernVariableWrite {
    expected: TavernVariableVersion,
    variables_json: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TavernSwipeVariableChange {
    active_id: String,
    write: TavernVariableWrite,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TavernMessageChange {
    id: String,
    text: Option<String>,
    variables: Option<TavernVariableWrite>,
    swipe_variables: Option<Vec<TavernVariableWrite>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TavernMessageCreating {
    role: String,
    message: String,
    data: Option<serde_json::Map<String, Value>>,
}

fn text(parts: &[MessagePart]) -> String {
    parts
        .iter()
        .filter_map(|part| match part {
            MessagePart::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn chat_snapshot(
    connection: &Connection,
    conversation_id: &str,
    epoch: &str,
) -> Result<Value, CoreError> {
    let messages = load_messages(connection, conversation_id)?;
    // Resolve the binding even when the conversation has no messages.
    let chat = snapshot(
        connection,
        conversation_id,
        TavernVariableScope::Chat,
        epoch,
    )?;
    let (character_id, assistant, user): (Option<String>, String, String) = connection.query_row(
        "SELECT v.character_id, COALESCE(c.name, 'Assistant'), COALESCE(p.name, 'User')
         FROM conversations v LEFT JOIN characters c ON c.id=v.character_id
         LEFT JOIN personas p ON p.id=v.persona_id WHERE v.id=?1",
        [conversation_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let mut variables = serde_json::Map::new();
    for (key, value) in [
        ("chat", chat),
        (
            "global",
            snapshot(
                connection,
                conversation_id,
                TavernVariableScope::Global,
                epoch,
            )?,
        ),
        (
            "preset",
            snapshot(
                connection,
                conversation_id,
                TavernVariableScope::Preset,
                epoch,
            )?,
        ),
    ] {
        variables.insert(key.into(), json!(value));
    }
    if character_id.is_some() {
        variables.insert(
            "character".into(),
            json!(snapshot(
                connection,
                conversation_id,
                TavernVariableScope::Character,
                epoch
            )?),
        );
    }
    let mut output = Vec::new();
    for message in &messages {
        let data = snapshot(
            connection,
            conversation_id,
            TavernVariableScope::Message {
                message_id: message.id.clone(),
            },
            epoch,
        )?;
        variables.insert(format!("message:{}", message.id), json!(data));
        let mut statement = connection.prepare(
            "SELECT id FROM messages WHERE conversation_id=?1 AND
             (id=?2 OR variant_group_id=(SELECT variant_group_id FROM messages WHERE id=?2)) ORDER BY position",
        )?;
        let variants = statement
            .query_map(params![conversation_id, message.id], |row| {
                row.get::<_, String>(0)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let swipe_id = variants
            .iter()
            .position(|id| id == &message.id)
            .ok_or_else(|| CoreError::storage("Active assistant variant is missing"))?;
        let mut swipes = Vec::new();
        let mut swipes_data = Vec::new();
        for id in &variants {
            swipes.push(text(&load_parts(connection, id)?));
            let owner = format!("message:{id}");
            let (revision, raw) = super::load(connection, &owner)?;
            variables.insert(
                owner.clone(),
                json!(TavernVariableSnapshot {
                    version: TavernVariableVersion {
                        scope: TavernVariableScope::Message {
                            message_id: id.clone()
                        },
                        owner,
                        revision,
                        epoch: epoch.into(),
                    },
                    variables_json: raw.clone(),
                }),
            );
            swipes_data.push(
                serde_json::from_str::<Value>(&raw)
                    .map_err(|_| CoreError::storage("Invalid message variable JSON"))?,
            );
        }
        output.push(json!({
            "id": message.id, "role": message.role.as_str(), "status": message.status.as_str(),
            "name": match message.role { MessageRole::User => user.as_str(), MessageRole::Assistant => assistant.as_str(), other => other.as_str() },
            "text": text(&message.parts), "is_hidden": false, "extra": {},
            "swipe_id": swipe_id, "swipe_ids":variants, "swipes": swipes, "swipes_data": swipes_data,
        }));
    }
    let mut scripts = serde_json::Map::new();
    let mut regexes = serde_json::Map::new();
    let mut script_ids = HashSet::new();
    for scope in ["global", "preset", "character"] {
        if scope == "character" && character_id.is_none() {
            continue;
        }
        let script_snapshot = super::scripts::snapshot(connection, conversation_id, scope, epoch)?;
        let trees = script_snapshot["trees"]
            .as_array()
            .ok_or_else(|| CoreError::storage("Invalid script trees"))?;
        for tree in trees {
            let children = tree["scripts"].as_array();
            for item in std::iter::once(tree).chain(children.into_iter().flatten()) {
                let id = item["id"]
                    .as_str()
                    .ok_or_else(|| CoreError::storage("Invalid script identity"))?;
                if !script_ids.insert(id.to_owned()) {
                    return Err(CoreError::tavern_conflict(
                        "Script identity collides across scopes",
                    ));
                }
            }
        }
        scripts.insert(scope.into(), script_snapshot);
        regexes.insert(
            scope.into(),
            super::regexes::snapshot(connection, conversation_id, scope, epoch)?,
        );
    }
    let configuration = Storage::resolve_prompt_configuration_from(connection, conversation_id)?;
    let card_raw: Option<String> = connection
        .query_row(
            "SELECT raw_json FROM character_card_raw WHERE character_id=?1",
            [&character_id],
            |row| row.get(0),
        )
        .optional()?;
    let card_runtime = card_raw
        .map(|raw| {
            let raw: Value = serde_json::from_str(&raw)
                .map_err(|_| CoreError::storage("Invalid stored character card"))?;
            let data = crate::card::parse::card_fields(&raw);
            Ok::<_, CoreError>(
                json!({"depth_prompt":data.pointer("/extensions/depth_prompt"),
                "character_version":data.get("character_version")}),
            )
        })
        .transpose()?;
    let card_runtime = card_runtime.unwrap_or(Value::Null);
    let creator_notes = configuration
        .card
        .as_ref()
        .map(|card| card.creator_notes.clone());
    let greetings = configuration.card.as_ref().map(
        |card| json!({"first_mes":card.first_mes,"alternate_greetings":card.alternate_greetings}),
    );
    let send_if_empty = configuration
        .interop
        .as_ref()
        .and_then(|runtime| runtime.settings["send_if_empty"].as_str())
        .unwrap_or("")
        .to_owned();
    let card = configuration
        .card
        .unwrap_or_else(|| crate::preset::CardPromptFields {
            description: configuration
                .character
                .as_ref()
                .map(|value| value.definition.clone())
                .unwrap_or_default(),
            ..Default::default()
        });
    let macro_environment = json!({
        "user": user, "char": assistant, "notchar": user, "group": assistant,
        "charifnotgroup": assistant, "groupnotmuted": assistant,
        "description": card.description, "personality": card.personality,
        "scenario": card.scenario, "mesexamplesraw": card.mes_example,
        "charprompt": card.system_prompt, "charinstruction": card.post_history_instructions,
        "charjailbreak": card.post_history_instructions,
        "persona": configuration.persona.map(|value| value.content).unwrap_or_default(),
    });
    let worldbooks = super::worldbooks::snapshot(connection, conversation_id)?;
    Ok(
        json!({"conversation_id": conversation_id, "epoch": epoch, "transcript": fingerprint(&messages)?, "variables": variables, "messages": output, "scripts": scripts, "regexes": regexes, "macro_environment": macro_environment, "send_if_empty": send_if_empty, "depth_prompt": card_runtime["depth_prompt"], "creator_notes":creator_notes, "character_version":card_runtime["character_version"], "greetings":greetings, "worldbooks":worldbooks, "host_settings":super::host_settings::snapshot(connection)?}),
    )
}

fn save_swipe_variables(
    connection: &Connection,
    conversation_id: &str,
    epoch: &str,
    messages: &[crate::domain::Message],
    changes: Vec<TavernSwipeVariableChange>,
) -> Result<serde_json::Map<String, Value>, CoreError> {
    let mut seen = HashSet::new();
    let mut saved = serde_json::Map::new();
    for change in changes {
        let expected = &change.write.expected;
        let TavernVariableScope::Message { message_id } = &expected.scope else {
            return Err(CoreError::invalid_input(
                "saveChat requires message variables",
            ));
        };
        if expected.epoch != epoch
            || !seen.insert(message_id.clone())
            || !messages
                .iter()
                .any(|message| message.id == change.active_id)
        {
            return Err(CoreError::tavern_conflict(
                "saveChat message identity changed",
            ));
        }
        let belongs: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM messages WHERE id=?1 AND conversation_id=?2
                  AND (id=?3 OR variant_group_id=(SELECT variant_group_id FROM messages WHERE id=?3)))",
                params![message_id, conversation_id, change.active_id], |row| row.get(0),
            )?;
        if !belongs {
            return Err(CoreError::tavern_conflict(
                "saveChat swipe identity changed",
            ));
        }
        let owner = super::Owner {
            key: format!("message:{message_id}"),
            conversation: None,
            character: None,
            preset: None,
            message: Some(message_id.clone()),
        };
        let result =
            super::replace_owned(connection, owner, expected, &change.write.variables_json)?;
        saved.insert(message_id.clone(), json!(result));
    }
    Ok(saved)
}

impl Storage {
    pub(crate) fn save_tavern_swipe_variables(
        &self,
        conversation_id: &str,
        epoch: &str,
        expected_transcript: &str,
        changes: Vec<TavernSwipeVariableChange>,
    ) -> Result<Value, CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        snapshot(
            &transaction,
            conversation_id,
            TavernVariableScope::Chat,
            epoch,
        )?;
        let messages = load_messages(&transaction, conversation_id)?;
        if fingerprint(&messages)? != expected_transcript {
            return Err(CoreError::tavern_conflict(
                "Transcript changed before saveChat",
            ));
        }
        let saved = save_swipe_variables(&transaction, conversation_id, epoch, &messages, changes)?;
        transaction.commit()?;
        Ok(Value::Object(saved))
    }
    pub(crate) fn create_tavern_messages(
        &self,
        conversation_id: &str,
        epoch: &str,
        expected_transcript: &str,
        creating: Vec<TavernMessageCreating>,
    ) -> Result<Value, CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let before = load_messages(&transaction, conversation_id)?;
        if fingerprint(&before)? != expected_transcript {
            return Err(CoreError::tavern_conflict(
                "Transcript changed since the assistant snapshot",
            ));
        }
        snapshot(
            &transaction,
            conversation_id,
            TavernVariableScope::Chat,
            epoch,
        )?;
        let position: i64 = transaction.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM messages WHERE conversation_id=?1",
            [conversation_id],
            |row| row.get(0),
        )?;
        let now = crate::storage::now_ms()?;
        for (index, creating) in creating.iter().enumerate() {
            let role = MessageRole::parse(&creating.role)
                .filter(|role| *role != MessageRole::Tool)
                .ok_or_else(|| CoreError::invalid_input("Unsupported assistant message role"))?;
            let id = uuid::Uuid::new_v4().to_string();
            transaction.execute(
                "INSERT INTO messages(id, conversation_id, role, status, position, created_at_ms)
                 VALUES (?1, ?2, ?3, 'complete', ?4, ?5)",
                params![
                    id,
                    conversation_id,
                    role.as_str(),
                    position + index as i64,
                    now
                ],
            )?;
            let parts = [MessagePart::Text {
                text: creating.message.clone(),
            }];
            insert_parts(&transaction, &id, &parts)?;
            match role {
                MessageRole::User => crate::storage::search::index_user_message_parts(
                    &transaction,
                    conversation_id,
                    &id,
                    &parts,
                )?,
                MessageRole::Assistant => {
                    crate::storage::search::index_completed_assistant_message_parts(
                        &transaction,
                        conversation_id,
                        &id,
                        &parts,
                    )?
                }
                _ => {}
            }
            // Absence differs from an explicitly initialized empty variable object.
            if let Some(data) = &creating.data {
                let empty = snapshot(
                    &transaction,
                    conversation_id,
                    TavernVariableScope::Message { message_id: id },
                    epoch,
                )?;
                replace(
                    &transaction,
                    conversation_id,
                    &empty.version,
                    &serde_json::to_string(data)
                        .map_err(|_| CoreError::invalid_input("Invalid message variables"))?,
                )?;
            }
        }
        if !creating.is_empty() {
            transaction.execute(
                "UPDATE conversations SET updated_at_ms=?2, last_activity_at_ms=?2 WHERE id=?1",
                params![conversation_id, now],
            )?;
        }
        let mut result = chat_snapshot(&transaction, conversation_id, epoch)?;
        let new_messages = result["messages"]
            .as_array_mut()
            .ok_or_else(|| CoreError::storage("Invalid assistant message snapshot"))?
            .split_off(before.len());
        let mut new_variables = serde_json::Map::new();
        for message in &new_messages {
            let key = format!(
                "message:{}",
                message["id"]
                    .as_str()
                    .ok_or_else(|| CoreError::storage("Missing message identity"))?
            );
            new_variables.insert(key.clone(), result["variables"][&key].clone());
        }
        let result = json!({"messages": new_messages, "variables": new_variables, "transcript": result["transcript"]});
        transaction.commit()?;
        Ok(result)
    }

    pub(crate) fn load_tavern_snapshot(
        &self,
        conversation_id: &str,
        epoch: &str,
    ) -> Result<Value, CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let result = chat_snapshot(&transaction, conversation_id, epoch)?;
        transaction.commit()?;
        Ok(result)
    }

    pub(crate) fn apply_tavern_messages(
        &self,
        conversation_id: &str,
        epoch: &str,
        expected_transcript: &str,
        changes: Vec<TavernMessageChange>,
    ) -> Result<Value, CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        snapshot(
            &transaction,
            conversation_id,
            TavernVariableScope::Chat,
            epoch,
        )?;
        let mut messages = load_messages(&transaction, conversation_id)?;
        if fingerprint(&messages)? != expected_transcript {
            return Err(CoreError::tavern_conflict(
                "Transcript changed since the assistant snapshot",
            ));
        }
        let index: HashMap<_, _> = messages
            .iter()
            .enumerate()
            .map(|(i, m)| (m.id.clone(), i))
            .collect();
        let mut seen = HashSet::new();
        let mut updated_variables = serde_json::Map::new();
        let mut swipe_changes = Vec::new();
        let mut earliest_position: Option<i64> = None;
        for change in changes {
            if !seen.insert(change.id.clone()) {
                return Err(CoreError::invalid_input(
                    "Duplicate assistant message target",
                ));
            }
            let position = *index.get(&change.id).ok_or_else(|| {
                CoreError::tavern_conflict("Message is not in the active transcript")
            })?;
            let message = &mut messages[position];
            if message.status != MessageStatus::Complete {
                return Err(CoreError::tavern_unsupported(
                    "Editing incomplete messages is not yet supported",
                ));
            }
            if let Some(value) = change.text {
                let mut inserted = false;
                let mut parts = Vec::new();
                for part in &message.parts {
                    if matches!(part, MessagePart::Text { .. }) {
                        if !inserted {
                            parts.push(MessagePart::Text {
                                text: value.clone(),
                            });
                            inserted = true;
                        }
                    } else {
                        parts.push(part.clone());
                    }
                }
                if !inserted {
                    parts.insert(0, MessagePart::Text { text: value });
                }
                transaction.execute(
                    "DELETE FROM message_parts WHERE message_id=?1",
                    [&change.id],
                )?;
                insert_parts(&transaction, &change.id, &parts)?;
                // Non-text parts and their attachment associations remain unchanged.
                match message.role {
                    MessageRole::User => crate::storage::search::index_user_message_parts(
                        &transaction,
                        conversation_id,
                        &change.id,
                        &parts,
                    )?,
                    MessageRole::Assistant => {
                        crate::storage::search::index_completed_assistant_message_parts(
                            &transaction,
                            conversation_id,
                            &change.id,
                            &parts,
                        )?
                    }
                    _ => {}
                }
                message.parts = parts;
                let db_position: i64 = transaction.query_row(
                    "SELECT position FROM messages WHERE id=?1",
                    [&change.id],
                    |row| row.get(0),
                )?;
                earliest_position =
                    Some(earliest_position.map_or(db_position, |old| old.min(db_position)));
            }
            if let Some(writes) = change.swipe_variables {
                if change.variables.is_some() {
                    return Err(CoreError::invalid_input(
                        "Conflicting message variable writes",
                    ));
                }
                swipe_changes.extend(writes.into_iter().map(|write| TavernSwipeVariableChange {
                    active_id: change.id.clone(),
                    write,
                }));
            }
            if let Some(write) = change.variables {
                if write.expected.epoch != epoch
                    || write.expected.scope
                        != (TavernVariableScope::Message {
                            message_id: change.id.clone(),
                        })
                {
                    return Err(CoreError::tavern_conflict(
                        "Message variable identity changed",
                    ));
                }
                let saved = replace(
                    &transaction,
                    conversation_id,
                    &write.expected,
                    &write.variables_json,
                )?;
                updated_variables.insert(change.id, json!(saved));
            }
        }
        updated_variables.extend(save_swipe_variables(
            &transaction,
            conversation_id,
            epoch,
            &messages,
            swipe_changes,
        )?);
        if let Some(position) = earliest_position {
            // Keep the transcript; discard only derived results whose input changed.
            transaction.execute("DELETE FROM provider_continuations WHERE owner_message_id IN (SELECT id FROM messages WHERE conversation_id=?1 AND position>=?2)", params![conversation_id, position])?;
            transaction.execute("DELETE FROM chat_suggestions WHERE message_id IN (SELECT id FROM messages WHERE conversation_id=?1 AND position>=?2)", params![conversation_id, position])?;
            transaction.execute("DELETE FROM scene_state_snapshots WHERE conversation_id=?1 AND anchor_message_id IN (SELECT id FROM messages WHERE conversation_id=?1 AND position>=?2)", params![conversation_id, position])?;
            transaction.execute(
                "UPDATE conversations SET updated_at_ms=?2 WHERE id=?1",
                params![conversation_id, crate::storage::now_ms()?],
            )?;
        }
        let transcript = fingerprint(&messages)?;
        transaction.commit()?;
        Ok(json!({"transcript": transcript, "updated_variables": updated_variables}))
    }
}
