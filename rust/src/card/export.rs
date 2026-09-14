use std::{fs, path::Path};

use serde_json::json;

use crate::{
    card::{
        import::CardFileFormat,
        merge::{merge_card, synthesize_card},
        png_text,
    },
    error::CoreError,
    storage::Storage,
};

pub fn export_character_card(
    storage: &Storage,
    character_id: &str,
    format: CardFileFormat,
    dest_path: &Path,
) -> Result<(), CoreError> {
    let character = storage
        .get_character(character_id)?
        .ok_or_else(|| CoreError::not_found("Character not found for export"))?;

    let raw_opt = storage.get_character_card_raw(character_id)?;
    let mut merged_val = match raw_opt {
        Some(raw_bytes) => {
            let raw_val: serde_json::Value =
                serde_json::from_slice(&raw_bytes).map_err(|error| {
                    CoreError::storage(format!(
                        "stored character card JSON is invalid for {character_id}: {error}"
                    ))
                })?;
            merge_card(&raw_val, &character)
        }
        None => synthesize_card(&character),
    };
    storage.export_tavern_settings(
        &format!("character:{character_id}"),
        &mut merged_val["data"],
    )?;

    if let Some(parent) = dest_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    match format {
        CardFileFormat::Json => {
            let json_str = serde_json::to_string_pretty(&merged_val)
                .map_err(|e| CoreError::internal(format!("Failed to serialize card JSON: {e}")))?;
            fs::write(dest_path, json_str)?;
        }
        CardFileFormat::Png => {
            let base_image_bytes = if let Some(ref asset_id) = character.card_image_asset_id {
                match storage.get_asset(asset_id)? {
                    Some(asset) => {
                        let full_path = storage.asset_store().resolve_path(&asset.relative_path)?;
                        fs::read(&full_path).map_err(|error| {
                            CoreError::storage(format!(
                                "could not read card image asset {asset_id}: {error}"
                            ))
                        })?
                    }
                    None => {
                        return Err(CoreError::storage(format!(
                            "card image asset is missing from the database: {asset_id}"
                        )));
                    }
                }
            } else {
                png_text::MINIMAL_PNG.to_vec()
            };

            let ccv3_json_bytes = serde_json::to_vec(&merged_val)
                .map_err(|e| CoreError::internal(format!("Failed to serialize card JSON: {e}")))?;

            let mut chara_val = merged_val.clone();
            chara_val["spec"] = json!("chara_card_v2");
            chara_val["spec_version"] = json!("2.0");
            let chara_json_bytes = serde_json::to_vec(&chara_val)
                .map_err(|e| CoreError::internal(format!("Failed to serialize chara JSON: {e}")))?;

            let output_png = png_text::write_card_dual_chunks(
                &base_image_bytes,
                &chara_json_bytes,
                &ccv3_json_bytes,
            )?;
            fs::write(dest_path, output_png)?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{import::import_character_card, parse::parse_card};
    use crate::error::CoreErrorKind;

    const V3_RAW: &str = r#"{"spec":"chara_card_v3","spec_version":"3.0","data":{
        "name":"Sera","description":"A guard","personality":"brave","scenario":"night",
        "first_mes":"Halt!","alternate_greetings":["Who goes?"],
        "unknown_future_field":{"preserved":true},"fav":true,"chat":"chat_123.json"},
        "avatar":"sera.png","chat":"chat_123.json","fav":true}"#;

    #[test]
    fn roundtrip_json_preserves_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let imported =
            import_character_card(&storage, V3_RAW.as_bytes(), CardFileFormat::Json).unwrap();
        let _ = storage
            .update_character(&imported.character_id, "Sera Renamed", "Still a guard")
            .unwrap();

        let export_path = dir.path().join("exported.json");
        export_character_card(
            &storage,
            &imported.character_id,
            CardFileFormat::Json,
            &export_path,
        )
        .unwrap();

        let exported_bytes = fs::read(&export_path).unwrap();
        let parsed = parse_card(&exported_bytes).unwrap();
        assert_eq!(parsed.name, "Sera Renamed");
        assert_eq!(
            parsed.raw["data"]["unknown_future_field"]["preserved"],
            true
        );
        assert_eq!(parsed.raw["spec"], "chara_card_v3");
        assert_eq!(parsed.raw["spec_version"], "3.0");
        assert_eq!(parsed.raw["name"], "Sera Renamed");
    }

    #[test]
    fn roundtrip_png_preserves_image_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let input_png = png_text::write_card_chunk(
            png_text::MINIMAL_PNG,
            "ccv3",
            br#"{"spec":"chara_card_v3","spec_version":"3.0","data":{"name":"Visual"}}"#,
        )
        .unwrap();

        let imported = import_character_card(&storage, &input_png, CardFileFormat::Png).unwrap();

        let export_path = dir.path().join("exported.png");
        export_character_card(
            &storage,
            &imported.character_id,
            CardFileFormat::Png,
            &export_path,
        )
        .unwrap();

        let exported_png = fs::read(&export_path).unwrap();
        let (kw, chunk_json) = png_text::read_card_chunk(&exported_png).unwrap();
        assert_eq!(kw, "ccv3");
        let parsed = parse_card(&chunk_json).unwrap();
        assert_eq!(parsed.name, "Visual");

        // Verify IDAT chunk data is preserved
        let extract_idat = |bytes: &[u8]| -> Vec<u8> {
            let mut offset = 8;
            while offset + 12 <= bytes.len() {
                let len =
                    u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
                let chunk_type = &bytes[offset + 4..offset + 8];
                if chunk_type == b"IDAT" {
                    return bytes[offset + 8..offset + 8 + len].to_vec();
                }
                offset += 12 + len;
            }
            panic!("No IDAT found");
        };

        assert_eq!(extract_idat(&input_png), extract_idat(&exported_png));
    }

    #[test]
    fn export_edits_name_merges_into_raw() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let imported =
            import_character_card(&storage, V3_RAW.as_bytes(), CardFileFormat::Json).unwrap();
        storage
            .update_character(&imported.character_id, "New Name", "New Def")
            .unwrap();

        let export_path = dir.path().join("test.json");
        export_character_card(
            &storage,
            &imported.character_id,
            CardFileFormat::Json,
            &export_path,
        )
        .unwrap();

        let content: serde_json::Value =
            serde_json::from_slice(&fs::read(&export_path).unwrap()).unwrap();
        assert_eq!(content["data"]["name"], "New Name");
        assert_eq!(content["name"], "New Name");
    }

    #[test]
    fn export_json_stamps_v3_envelope() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let v2_raw = r#"{"spec":"chara_card_v2","spec_version":"2.0","data":{"name":"V2Card","description":"Desc"}}"#;
        let imported =
            import_character_card(&storage, v2_raw.as_bytes(), CardFileFormat::Json).unwrap();

        let export_path = dir.path().join("stamped.json");
        export_character_card(
            &storage,
            &imported.character_id,
            CardFileFormat::Json,
            &export_path,
        )
        .unwrap();

        let content: serde_json::Value =
            serde_json::from_slice(&fs::read(&export_path).unwrap()).unwrap();
        assert_eq!(content["spec"], "chara_card_v3");
        assert_eq!(content["spec_version"], "3.0");
        assert_eq!(content["name"], "V2Card");
    }

    #[test]
    fn export_character_without_raw_synthesizes_card() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let character = storage
            .create_character("NativeHero", "Native definition")
            .unwrap();

        let export_path = dir.path().join("native.json");
        export_character_card(&storage, &character.id, CardFileFormat::Json, &export_path).unwrap();

        let content: serde_json::Value =
            serde_json::from_slice(&fs::read(&export_path).unwrap()).unwrap();
        assert_eq!(content["spec"], "chara_card_v3");
        assert_eq!(content["spec_version"], "3.0");
        assert_eq!(content["data"]["name"], "NativeHero");
        assert_eq!(content["data"]["description"], "Native definition");
    }

    #[test]
    fn export_strips_private_fields() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let imported =
            import_character_card(&storage, V3_RAW.as_bytes(), CardFileFormat::Json).unwrap();

        let export_path = dir.path().join("stripped.json");
        export_character_card(
            &storage,
            &imported.character_id,
            CardFileFormat::Json,
            &export_path,
        )
        .unwrap();

        let content: serde_json::Value =
            serde_json::from_slice(&fs::read(&export_path).unwrap()).unwrap();
        assert!(content.get("chat").is_none());
        assert!(content.get("avatar").is_none());
        assert!(content.get("fav").is_none());
        assert!(content["data"].get("chat").is_none());
        assert!(content["data"].get("avatar").is_none());
        assert!(content["data"].get("fav").is_none());
    }

    #[test]
    fn export_edited_definition_roundtrips_into_card() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let imported =
            import_character_card(&storage, V3_RAW.as_bytes(), CardFileFormat::Json).unwrap();

        // Simulate the RP library "Edit Character" flow: the user rewrites the
        // definition blob (which no longer matches the import-time segments).
        storage
            .update_character(
                &imported.character_id,
                "Sera",
                "A completely rewritten guard description",
            )
            .unwrap();

        let export_path = dir.path().join("edited.json");
        export_character_card(
            &storage,
            &imported.character_id,
            CardFileFormat::Json,
            &export_path,
        )
        .unwrap();

        let content: serde_json::Value =
            serde_json::from_slice(&fs::read(&export_path).unwrap()).unwrap();
        // The edited definition must survive the export (segment structure
        // was destroyed by the edit, so the blob lands in description).
        assert_eq!(
            content["data"]["description"],
            serde_json::json!("A completely rewritten guard description")
        );
        assert_eq!(content["data"]["personality"], serde_json::json!(""));
        assert_eq!(content["data"]["scenario"], serde_json::json!(""));
        // Re-importing the export yields the edited definition verbatim.
        let reimported = import_character_card(
            &storage,
            &fs::read(&export_path).unwrap(),
            CardFileFormat::Json,
        )
        .unwrap();
        let character = storage
            .get_character(&reimported.character_id)
            .unwrap()
            .unwrap();
        assert_eq!(
            character.definition,
            "A completely rewritten guard description"
        );
    }

    #[test]
    fn export_segment_edited_definition_maps_per_segment() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let imported =
            import_character_card(&storage, V3_RAW.as_bytes(), CardFileFormat::Json).unwrap();

        // The user edits the definition while preserving the three-segment
        // structure: per-segment mapping keeps the segment boundaries.
        storage
            .update_character(
                &imported.character_id,
                "Sera",
                "New guard post\n\n---\n\nbrave\n\n---\n\nnight shift",
            )
            .unwrap();

        let export_path = dir.path().join("segments.json");
        export_character_card(
            &storage,
            &imported.character_id,
            CardFileFormat::Json,
            &export_path,
        )
        .unwrap();

        let content: serde_json::Value =
            serde_json::from_slice(&fs::read(&export_path).unwrap()).unwrap();
        assert_eq!(
            content["data"]["description"],
            serde_json::json!("New guard post")
        );
        assert_eq!(content["data"]["personality"], serde_json::json!("brave"));
        assert_eq!(
            content["data"]["scenario"],
            serde_json::json!("night shift")
        );
    }

    #[test]
    fn export_rejects_corrupt_stored_card_json() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();
        let character = storage.create_character("Corrupt", "Definition").unwrap();
        {
            let conn = storage.lock().unwrap();
            conn.execute(
                "INSERT INTO character_card_raw(character_id, raw_json, imported_at_ms, format)
                 VALUES (?1, '{', 0, 'json')",
                [&character.id],
            )
            .unwrap();
        }
        let export_path = dir.path().join("corrupt.json");

        let error =
            export_character_card(&storage, &character.id, CardFileFormat::Json, &export_path)
                .unwrap_err();

        assert_eq!(error.kind, CoreErrorKind::Storage);
        assert!(!export_path.exists());
    }

    #[test]
    fn png_export_rejects_missing_stored_image() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();
        let input_png = png_text::write_card_chunk(
            png_text::MINIMAL_PNG,
            "ccv3",
            br#"{"spec":"chara_card_v3","spec_version":"3.0","data":{"name":"Missing"}}"#,
        )
        .unwrap();
        let imported = import_character_card(&storage, &input_png, CardFileFormat::Png).unwrap();
        let character = storage
            .get_character(&imported.character_id)
            .unwrap()
            .unwrap();
        let asset = storage
            .get_asset(character.card_image_asset_id.as_deref().unwrap())
            .unwrap()
            .unwrap();
        storage
            .asset_store()
            .delete_file(&asset.relative_path)
            .unwrap();
        let export_path = dir.path().join("missing.png");

        let error =
            export_character_card(&storage, &character.id, CardFileFormat::Png, &export_path)
                .unwrap_err();

        assert_eq!(error.kind, CoreErrorKind::Storage);
        assert!(!export_path.exists());
    }
}
