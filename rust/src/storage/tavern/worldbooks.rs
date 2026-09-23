use super::{Owner, resolve_owner};
use crate::{error::CoreError, storage::Storage, tavern::TavernVariableScope};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use uuid::Uuid;

mod data;
mod settings;

pub(super) fn init_schema(connection: &Connection) -> Result<(), CoreError> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS tavern_worldbooks (
            name TEXT PRIMARY KEY, revision TEXT NOT NULL,
            data_json TEXT NOT NULL CHECK(json_valid(data_json) AND json_type(data_json)='object')
        );
        CREATE TABLE IF NOT EXISTS tavern_worldbook_bindings (
            owner TEXT PRIMARY KEY,
            character_id TEXT UNIQUE REFERENCES characters(id) ON DELETE CASCADE,
            conversation_id TEXT UNIQUE REFERENCES conversations(id) ON DELETE CASCADE,
            revision TEXT NOT NULL,
            data_json TEXT NOT NULL CHECK(json_valid(data_json) AND json_type(data_json)='object'),
            CHECK((owner='global' AND character_id IS NULL AND conversation_id IS NULL)
               OR (owner='character:'||character_id AND character_id IS NOT NULL AND conversation_id IS NULL)
               OR (owner='chat:'||conversation_id AND conversation_id IS NOT NULL AND character_id IS NULL))
        );",
    )?;
    Ok(())
}

fn owner(connection: &Connection, conversation: &str, scope: &str) -> Result<Owner, CoreError> {
    resolve_owner(
        connection,
        conversation,
        &match scope {
            "global" => TavernVariableScope::Global,
            "character" => TavernVariableScope::Character,
            "chat" => TavernVariableScope::Chat,
            _ => return Err(CoreError::invalid_input("Invalid worldbook binding scope")),
        },
    )
}

fn load(connection: &Connection, name: &str) -> Result<Option<Value>, CoreError> {
    let row: Option<(String, String)> = connection
        .query_row(
            "SELECT revision,data_json FROM tavern_worldbooks WHERE name=?1",
            [name],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    row.map(|(revision, text)| {
        let data: Value = serde_json::from_str(&text)
            .map_err(|_| CoreError::storage("Invalid worldbook JSON"))?;
        Ok(json!({"name":name,"revision":revision,"data":data}))
    })
    .transpose()
}

fn valid_name(name: &str) -> Result<(), CoreError> {
    if name.trim().is_empty() || name.len() > 512 || name.contains('\0') {
        return Err(CoreError::invalid_input("Invalid worldbook name"));
    }
    Ok(())
}

// Called inside the caller's transaction: a crash cannot import a book without
// recording its character binding, or cause a second import on the next open.
fn binding(connection: &Connection, target: &Owner, scope: &str) -> Result<Value, CoreError> {
    let saved: Option<(String, String)> = connection
        .query_row(
            "SELECT revision,data_json FROM tavern_worldbook_bindings WHERE owner=?1",
            [&target.key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (revision, value) = if let Some((revision, text)) = saved {
        (
            revision,
            serde_json::from_str::<Value>(&text)
                .map_err(|_| CoreError::storage("Invalid worldbook binding"))?,
        )
    } else {
        let mut value = match scope {
            "global" => json!({"names":[]}),
            "character" => json!({"primary":null,"additional":[]}),
            _ => json!({"name":null}),
        };
        if let Some(id) = &target.character {
            let raw: Option<(String,String)>=connection.query_row(
                "SELECT c.name,r.raw_json FROM characters c JOIN character_card_raw r ON r.character_id=c.id WHERE c.id=?1",[id],
                |row|Ok((row.get(0)?,row.get(1)?)),
            ).optional()?;
            if let Some((character_name, raw)) = raw {
                let raw: Value = serde_json::from_str(&raw)
                    .map_err(|_| CoreError::storage("Invalid character card"))?;
                let fields = raw
                    .get("data")
                    .filter(|value| value.is_object())
                    .unwrap_or(&raw);
                if let Some(book) = fields
                    .get("character_book")
                    .filter(|value| !value.is_null())
                {
                    let mut book = data::from_character_book(book)?;
                    let base = fields
                        .pointer("/character_book/name")
                        .and_then(Value::as_str)
                        .filter(|name| !name.trim().is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("{character_name}'s Lorebook"));
                    valid_name(&base)?;
                    let mut name = base.clone();
                    let mut suffix = 2;
                    while load(connection, &name)?.is_some() {
                        let tail = format!(" ({suffix})");
                        let mut end = base.len().min(512_usize.saturating_sub(tail.len()));
                        while !base.is_char_boundary(end) {
                            end -= 1;
                        }
                        name = format!("{}{tail}", &base[..end]);
                        suffix += 1;
                    }
                    valid_name(&name)?;
                    data::normalize(&mut book)?;
                    connection.execute(
                        "INSERT INTO tavern_worldbooks(name,revision,data_json) VALUES(?1,?2,?3)",
                        params![name, Uuid::new_v4().to_string(), book.to_string()],
                    )?;
                    value["primary"] = json!(name);
                } else if let Some(name) = fields
                    .pointer("/extensions/world")
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
                {
                    // Retain unresolved external references so generation can report
                    // the missing dependency instead of silently omitting a book.
                    value["primary"] = json!(name);
                }
            }
        }
        let revision = Uuid::new_v4().to_string();
        connection.execute("INSERT INTO tavern_worldbook_bindings(owner,character_id,conversation_id,revision,data_json) VALUES(?1,?2,?3,?4,?5)",
            params![target.key,target.character,target.conversation,revision,value.to_string()])?;
        (revision, value)
    };
    Ok(json!({"scope":scope,"owner":target.key,"revision":revision,"data":value}))
}

pub(super) fn snapshot(connection: &Connection, conversation: &str) -> Result<Value, CoreError> {
    let mut bindings = serde_json::Map::new();
    let has_character: bool = connection.query_row(
        "SELECT character_id IS NOT NULL FROM conversations WHERE id=?1",
        [conversation],
        |row| row.get(0),
    )?;
    for scope in ["global", "chat", "character"] {
        if scope == "character" && !has_character {
            continue;
        }
        let target = owner(connection, conversation, scope)?;
        bindings.insert(scope.into(), binding(connection, &target, scope)?);
    }
    // The editor can display an unbound book, so its refresh token must include
    // every book revision even though only bound books contribute scan entries.
    let mut statement =
        connection.prepare("SELECT name,revision FROM tavern_worldbooks ORDER BY name")?;
    let catalog_versions = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let names = catalog_versions
        .iter()
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    let global = data::binding_names("global", &bindings["global"]["data"])?;
    let chat = data::binding_names("chat", &bindings["chat"]["data"])?;
    let character = if has_character {
        data::binding_names("character", &bindings["character"]["data"])?
    } else {
        Vec::new()
    };
    let settings = settings::snapshot(connection)?;
    let mut groups = Vec::new();
    let mut missing = Vec::new();
    let mut versions = Vec::new();
    // ST chat -> character -> global priority, with cross-scope deduplication.
    let mut seen = std::collections::HashSet::new();
    let character: Vec<_> = character
        .into_iter()
        .filter(|name| seen.insert(name.clone()))
        .collect();
    for names in [
        chat.iter()
            .filter(|name| !global.contains(name))
            .collect::<Vec<_>>(),
        character
            .iter()
            .filter(|name| !global.contains(name) && !chat.contains(name))
            .collect(),
        global.iter().collect(),
    ] {
        let mut entries = Vec::new();
        for name in names {
            if let Some(book) = load(connection, name)? {
                versions.push(json!([name, book["revision"]]));
                let mut raw_entries = book["data"]["entries"]
                    .as_object()
                    .ok_or_else(|| CoreError::storage("Invalid worldbook entries"))?
                    .values()
                    .collect::<Vec<_>>();
                raw_entries.sort_by_key(|entry| entry["uid"].as_u64());
                for raw in raw_entries {
                    let mut entry = raw.clone();
                    entry["world"] = json!(name);
                    entry["revision"] = book["revision"].clone();
                    entries.push(entry);
                }
            } else {
                missing.push(name);
            }
        }
        // Stable sorting is significant for equal-order entries across books.
        entries.sort_by(|a, b| {
            b["order"]
                .as_f64()
                .unwrap_or(100.0)
                .total_cmp(&a["order"].as_f64().unwrap_or(100.0))
        });
        groups.push(entries);
    }
    let mut groups = groups.into_iter();
    let mut entries = groups.next().unwrap_or_default();
    let character = groups.next().unwrap_or_default();
    let global = groups.next().unwrap_or_default();
    match settings["data"]["insertion_strategy"].as_str() {
        Some("character_first") => {
            entries.extend(character);
            entries.extend(global);
        }
        Some("global_first") => {
            entries.extend(global);
            entries.extend(character);
        }
        Some("evenly") => {
            let mut combined = global;
            combined.extend(character);
            combined.sort_by(|a, b| {
                b["order"]
                    .as_f64()
                    .unwrap_or(100.0)
                    .total_cmp(&a["order"].as_f64().unwrap_or(100.0))
            });
            entries.extend(combined);
        }
        _ => return Err(CoreError::storage("Invalid worldbook insertion strategy")),
    }
    Ok(
        json!({"names":names,"catalog_versions":catalog_versions,"bindings":bindings,"entries":entries,"missing":missing,"versions":versions,"settings":settings}),
    )
}

pub(super) fn export(
    connection: &Connection,
    owner: &str,
    output: &mut Value,
) -> Result<(), CoreError> {
    if !owner.starts_with("character:") {
        return Ok(());
    }
    let binding: Option<String> = connection
        .query_row(
            "SELECT data_json FROM tavern_worldbook_bindings WHERE owner=?1",
            [owner],
            |row| row.get(0),
        )
        .optional()?;
    let Some(binding) = binding else {
        return Ok(());
    };
    let binding: Value = serde_json::from_str(&binding)
        .map_err(|_| CoreError::storage("Invalid worldbook binding"))?;
    if let Some(name) = binding["primary"].as_str() {
        let book = load(connection, name)?
            .ok_or_else(|| CoreError::not_found("Cannot export missing primary worldbook"))?;
        output["character_book"] = data::to_character_book(name, &book["data"]);
    } else {
        output
            .as_object_mut()
            .ok_or_else(|| CoreError::storage("Invalid character export"))?
            .remove("character_book");
    }
    if output["extensions"].is_null() {
        output["extensions"] = json!({});
    }
    let extensions = output["extensions"]
        .as_object_mut()
        .ok_or_else(|| CoreError::storage("Invalid character export extensions"))?;
    if let Some(name) = binding["primary"].as_str() {
        extensions.insert("world".into(), json!(name));
    } else {
        extensions.remove("world");
    }
    Ok(())
}

#[derive(serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum WorldbookCommand {
    GetOrCreateChat {
        name: Option<String>,
    },
    Get {
        name: String,
    },
    Save {
        name: String,
        expected: Option<String>,
        data: Value,
    },
    Delete {
        name: String,
        expected: Option<String>,
    },
    Settings {
        revision: String,
        data: Value,
        global_revision: Option<String>,
        global_names: Option<Vec<String>>,
    },
    Bind {
        scope: String,
        revision: String,
        data: Value,
    },
}

fn update_binding(
    connection: &Connection,
    conversation: &str,
    scope: &str,
    revision: &str,
    data: Value,
) -> Result<(), CoreError> {
    let target = owner(connection, conversation, scope)?;
    if binding(connection, &target, scope)?["revision"] != revision {
        return Err(CoreError::tavern_conflict("Worldbook binding changed"));
    }
    let names = data::binding_names(scope, &data)?;
    for name in names {
        if load(connection, &name)?.is_none() {
            return Err(CoreError::not_found("Worldbook binding target not found"));
        }
    }
    connection.execute(
        "UPDATE tavern_worldbook_bindings SET revision=?1,data_json=?2 WHERE owner=?3",
        params![Uuid::new_v4().to_string(), data.to_string(), target.key],
    )?;
    Ok(())
}

impl Storage {
    /// Whether the bound worldbooks can contribute anything. Native generation
    /// scans only when a bound book exists and at least one entry is enabled, so
    /// conversations without books never pay for a JS evaluation and a book with
    /// every entry disabled stays inert exactly as it is in SillyTavern.
    pub(crate) fn tavern_worldbook_scan_required(
        &self,
        conversation: &str,
    ) -> Result<bool, CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let books = snapshot(&transaction, conversation)?;
        transaction.commit()?;
        Ok(!books["missing"].as_array().unwrap().is_empty()
            || books["entries"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["disable"] != true))
    }

    pub(crate) fn tavern_worldbook_command(
        &self,
        conversation: &str,
        command: WorldbookCommand,
    ) -> Result<Value, CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        snapshot(&transaction, conversation)?;
        let result = match command {
            WorldbookCommand::GetOrCreateChat { name } => {
                let target = owner(&transaction, conversation, "chat")?;
                let current = binding(&transaction, &target, "chat")?;
                if let Some(name) = current["data"]["name"].as_str() {
                    json!(name)
                } else {
                    let name = name
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| format!("Chat_Book_{}", conversation.replace('-', "_")));
                    valid_name(&name)?;
                    if load(&transaction, &name)?.is_some() {
                        return Err(CoreError::invalid_input(
                            "Chat worldbook name already exists",
                        ));
                    }
                    transaction.execute(
                        "INSERT INTO tavern_worldbooks(name,revision,data_json) VALUES(?1,?2,?3)",
                        params![
                            name,
                            Uuid::new_v4().to_string(),
                            json!({"entries":{}}).to_string()
                        ],
                    )?;
                    transaction.execute("UPDATE tavern_worldbook_bindings SET revision=?1,data_json=?2 WHERE owner=?3",params![Uuid::new_v4().to_string(),json!({"name":name}).to_string(),target.key])?;
                    json!(name)
                }
            }
            WorldbookCommand::Get { name } => load(&transaction, &name)?
                .ok_or_else(|| CoreError::not_found("Worldbook not found"))?,
            WorldbookCommand::Save {
                name,
                expected,
                mut data,
            } => {
                valid_name(&name)?;
                data::normalize(&mut data)?;
                let old = load(&transaction, &name)?;
                if old.as_ref().and_then(|book| book["revision"].as_str()) != expected.as_deref() {
                    return Err(CoreError::tavern_conflict("Worldbook changed"));
                }
                let created = old.is_none();
                transaction.execute("INSERT INTO tavern_worldbooks(name,revision,data_json) VALUES(?1,?2,?3) ON CONFLICT(name) DO UPDATE SET revision=excluded.revision,data_json=excluded.data_json",
                    params![name,Uuid::new_v4().to_string(),data.to_string()])?;
                json!({"created":created,"book":load(&transaction,&name)?})
            }
            WorldbookCommand::Delete { name, expected } => {
                let old = load(&transaction, &name)?;
                if old.as_ref().and_then(|book| book["revision"].as_str()) != expected.as_deref() {
                    return Err(CoreError::tavern_conflict("Worldbook changed"));
                }
                if old.is_some() {
                    let mut statement = transaction
                        .prepare("SELECT owner,data_json FROM tavern_worldbook_bindings")?;
                    let bindings = statement
                        .query_map([], |row| {
                            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                        })?
                        .collect::<Result<Vec<_>, _>>()?;
                    for (owner, raw) in bindings {
                        let mut value: Value = serde_json::from_str(&raw)
                            .map_err(|_| CoreError::storage("Invalid worldbook binding"))?;
                        let before = value.clone();
                        for key in ["name", "primary"] {
                            if value[key] == name {
                                value[key] = Value::Null;
                            }
                        }
                        for key in ["names", "additional"] {
                            if let Some(names) = value.get_mut(key).and_then(Value::as_array_mut) {
                                names.retain(|value| value != &name);
                            }
                        }
                        if before != value {
                            transaction.execute("UPDATE tavern_worldbook_bindings SET revision=?1,data_json=?2 WHERE owner=?3",params![Uuid::new_v4().to_string(),value.to_string(),owner])?;
                        }
                    }
                }
                json!({"deleted":transaction.execute("DELETE FROM tavern_worldbooks WHERE name=?1",[name])?!=0})
            }
            WorldbookCommand::Settings {
                revision,
                data,
                global_revision,
                global_names,
            } => {
                settings::save(&transaction, &revision, data)?;
                match (global_revision, global_names) {
                    (Some(revision), Some(names)) => update_binding(
                        &transaction,
                        conversation,
                        "global",
                        &revision,
                        json!({"names":names}),
                    )?,
                    (None, None) => {}
                    _ => {
                        return Err(CoreError::invalid_input(
                            "Incomplete global worldbook settings",
                        ));
                    }
                }
                json!({})
            }
            WorldbookCommand::Bind {
                scope,
                revision,
                data,
            } => {
                update_binding(&transaction, conversation, &scope, &revision, data)?;
                json!({})
            }
        };
        let metadata = snapshot(&transaction, conversation)?;
        transaction.commit()?;
        Ok(json!({"result":result,"metadata":metadata}))
    }
}
