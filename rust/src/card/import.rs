use std::collections::HashSet;

use crate::{
    asset::AssetOrigin,
    card::{parse::parse_card, png_text},
    error::{CoreError, CoreErrorKind},
    storage::{Storage, prompt_library::CharacterCardImport},
};

pub const MAX_CARD_PAYLOAD_BYTES: usize = 10 * 1024 * 1024; // 10 MiB

/// Separator used to join (description, personality, scenario) into the
/// single-domain `definition` field at import time, and to split it back into
/// segments at export time (see `merge.rs`).
pub const DEFINITION_SEPARATOR: &str = "\n\n---\n\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardFileFormat {
    Json,
    Png,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportResult {
    pub character_id: String,
    pub name: String,
    pub format: String,
}

pub fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c == '/' || c == '\\' { '_' } else { c })
        .filter(|c| !c.is_control())
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Unnamed".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn assemble_definition(description: &str, personality: &str, scenario: &str) -> String {
    let mut parts = Vec::new();
    if !description.trim().is_empty() {
        parts.push(description.trim());
    }
    if !personality.trim().is_empty() {
        parts.push(personality.trim());
    }
    if !scenario.trim().is_empty() {
        parts.push(scenario.trim());
    }
    parts.join(DEFINITION_SEPARATOR)
}

fn resolve_unique_name(storage: &Storage, base_name: &str) -> Result<String, CoreError> {
    let existing_names: HashSet<String> = storage
        .list_characters()?
        .into_iter()
        .map(|c| c.name)
        .collect();

    if !existing_names.contains(base_name) {
        return Ok(base_name.to_string());
    }

    let mut suffix = 2;
    loop {
        let candidate = format!("{base_name}_{suffix}");
        if !existing_names.contains(&candidate) {
            return Ok(candidate);
        }
        suffix += 1;
    }
}

pub fn import_character_card(
    storage: &Storage,
    bytes: &[u8],
    format: CardFileFormat,
) -> Result<ImportResult, CoreError> {
    let _assets = storage.reserve_asset_operation()?;
    if bytes.len() > MAX_CARD_PAYLOAD_BYTES {
        return Err(CoreError::invalid_input(format!(
            "Card payload size ({} bytes) exceeds maximum limit of {} bytes",
            bytes.len(),
            MAX_CARD_PAYLOAD_BYTES
        )));
    }

    let (card_data, format_str) = match format {
        CardFileFormat::Png => {
            let (_keyword, json_bytes) = png_text::read_card_chunk(bytes)?;
            let data = parse_card(&json_bytes)?;
            (data, "png")
        }
        CardFileFormat::Json => {
            let data = parse_card(bytes)?;
            (data, "json")
        }
    };

    let sanitized_name = sanitize_name(&card_data.name);
    let final_name = resolve_unique_name(storage, &sanitized_name)?;
    let definition = assemble_definition(
        &card_data.description,
        &card_data.personality,
        &card_data.scenario,
    );
    let raw_bytes = serde_json::to_vec(&card_data.raw).map_err(|e| {
        CoreError::card_parse(
            format!("Failed to serialize raw card JSON: {e}"),
            "import_character_card",
        )
    })?;

    let card_image_asset = if format == CardFileFormat::Png {
        let asset_name = format!("{}.png", sanitize_name(&card_data.name));
        match storage
            .asset_store()
            .import_bytes(bytes, Some(asset_name), AssetOrigin::Upload)
        {
            Ok(asset) => Some(asset),
            // A structurally valid card chunk may still embed an image that
            // cannot be stored as an asset. The card remains importable and
            // the UI reports that it has no card image.
            Err(error) if error.kind == CoreErrorKind::InvalidInput => {
                tracing::warn!(
                    target: "card::import",
                    error = %error,
                    "card image could not be stored as an asset"
                );
                None
            }
            Err(error) => return Err(error),
        }
    } else {
        None
    };

    let character = match storage.import_character_card_atomic(CharacterCardImport {
        name: &final_name,
        definition: &definition,
        first_message: card_data.first_message,
        alternate_greetings: card_data.alternate_greetings,
        card_image_asset: card_image_asset.as_ref(),
        raw_bytes: &raw_bytes,
        format: format_str,
    }) {
        Ok(character) => character,
        Err(error) => {
            if let Some(asset) = &card_image_asset
                && let Err(cleanup_error) = storage.asset_store().delete_file(&asset.relative_path)
            {
                tracing::warn!(
                    asset_id = %asset.id,
                    operation = "card_import_rollback",
                    %cleanup_error,
                    "failed to remove rolled-back card image"
                );
            }
            return Err(error);
        }
    };

    Ok(ImportResult {
        character_id: character.id,
        name: character.name,
        format: format_str.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const V3_JSON: &str = r#"{"spec":"chara_card_v3","spec_version":"3.0","data":{
        "name":"Sera","description":"A brave guard","personality":"Loyal","scenario":"Night patrol",
        "first_mes":"Halt! Who goes there?","alternate_greetings":["Stand down!","State your business."],
        "creator":"Alice","tags":["guard","rpg"],"creator_notes":"Notes here",
        "unknown_extra":{"foo":"bar"}}}"#;

    #[test]
    fn import_json_card_persists_domain_and_raw() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let res =
            import_character_card(&storage, V3_JSON.as_bytes(), CardFileFormat::Json).unwrap();
        assert_eq!(res.name, "Sera");
        assert_eq!(res.format, "json");

        let character = storage.get_character(&res.character_id).unwrap().unwrap();
        assert_eq!(character.name, "Sera");
        assert!(character.definition.contains("A brave guard"));
        assert!(character.definition.contains("Loyal"));
        assert!(character.definition.contains("Night patrol"));
        assert_eq!(
            character.first_message.as_deref(),
            Some("Halt! Who goes there?")
        );
        assert_eq!(character.alternate_greetings.len(), 2);
        assert_eq!(character.card_image_asset_id, None);

        let raw = storage
            .get_character_card_raw(&res.character_id)
            .unwrap()
            .unwrap();
        let raw_val: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(raw_val["data"]["unknown_extra"]["foo"], "bar");
    }

    #[test]
    fn import_png_card_reads_ccv3_first() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let v2_json = br#"{"spec":"chara_card_v2","spec_version":"2.0","data":{"name":"OldName","description":"Old"}}"#;
        let v3_json = br#"{"spec":"chara_card_v3","spec_version":"3.0","data":{"name":"NewName","description":"New","first_mes":"Hi!"}}"#;

        let png =
            png_text::write_card_dual_chunks(png_text::MINIMAL_PNG, v2_json, v3_json).unwrap();

        let res = import_character_card(&storage, &png, CardFileFormat::Png).unwrap();
        assert_eq!(res.name, "NewName");
        assert_eq!(res.format, "png");

        let character = storage.get_character(&res.character_id).unwrap().unwrap();
        assert_eq!(character.name, "NewName");
        assert_eq!(character.first_message.as_deref(), Some("Hi!"));
        assert!(character.card_image_asset_id.is_some());
    }

    #[test]
    fn import_rejects_oversized_payload() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let huge = vec![0u8; MAX_CARD_PAYLOAD_BYTES + 1];
        assert!(import_character_card(&storage, &huge, CardFileFormat::Json).is_err());
    }

    #[test]
    fn import_name_collision_appends_suffix() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let res1 =
            import_character_card(&storage, V3_JSON.as_bytes(), CardFileFormat::Json).unwrap();
        assert_eq!(res1.name, "Sera");

        let res2 =
            import_character_card(&storage, V3_JSON.as_bytes(), CardFileFormat::Json).unwrap();
        assert_eq!(res2.name, "Sera_2");

        let res3 =
            import_character_card(&storage, V3_JSON.as_bytes(), CardFileFormat::Json).unwrap();
        assert_eq!(res3.name, "Sera_3");
    }

    #[test]
    fn import_name_sanitized() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let json = r#"{"name":"  Alice / Bob \\ Charlie  ","description":"Clean"}"#;
        let res = import_character_card(&storage, json.as_bytes(), CardFileFormat::Json).unwrap();
        assert_eq!(res.name, "Alice _ Bob _ Charlie");
    }

    #[test]
    fn import_png_tolerates_unusable_card_image() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let card_json = br#"{"name":"NoImg","description":"d"}"#;
        let mut png =
            png_text::write_card_chunk(png_text::MINIMAL_PNG, "chara", card_json).unwrap();
        // Zero out the IHDR width while keeping the chunk CRC valid, so the
        // card chunk still parses but the embedded image cannot be stored as
        // an asset (zero dimensions are rejected by the asset store).
        png[16..20].copy_from_slice(&0u32.to_be_bytes());
        let crc = png_text::crc32(&png[12..29]);
        png[29..33].copy_from_slice(&crc.to_be_bytes());

        let res = import_character_card(&storage, &png, CardFileFormat::Png).unwrap();
        let character = storage.get_character(&res.character_id).unwrap().unwrap();
        assert_eq!(character.name, "NoImg");
        assert!(character.first_message.is_none());
        // The unusable image is dropped, but everything else imports.
        assert_eq!(character.card_image_asset_id, None);
        let raw = storage
            .get_character_card_raw(&res.character_id)
            .unwrap()
            .unwrap();
        let raw_val: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(raw_val["name"], serde_json::json!("NoImg"));
    }

    #[test]
    fn import_failure_rolls_back_database_rows_and_materialized_image() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();
        {
            let conn = storage.lock().unwrap();
            conn.execute_batch(
                "CREATE TRIGGER fail_card_raw_insert
                 BEFORE INSERT ON character_card_raw
                 BEGIN
                   SELECT RAISE(ABORT, 'raw write failed');
                 END;",
            )
            .unwrap();
        }
        let png = png_text::write_card_chunk(
            png_text::MINIMAL_PNG,
            "ccv3",
            br#"{"spec":"chara_card_v3","spec_version":"3.0","data":{"name":"Atomic"}}"#,
        )
        .unwrap();

        assert!(import_character_card(&storage, &png, CardFileFormat::Png).is_err());

        let conn = storage.lock().unwrap();
        for table in ["assets", "characters", "character_card_raw"] {
            let count: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(count, 0, "{table} should have rolled back");
        }
        drop(conn);
        assert!(
            std::fs::read_dir(storage.asset_store().assets_dir())
                .unwrap()
                .next()
                .is_none()
        );
    }
}
