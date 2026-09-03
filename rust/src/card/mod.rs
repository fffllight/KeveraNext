pub mod export;
pub mod import;
pub mod merge;
pub mod model;
pub mod parse;
pub mod png_text;

#[cfg(test)]
mod ecosystem_tests {
    // Round-trip fixtures shaped after the real ecosystem variants documented
    // in docs/sillytavern_character_card_v3_audit.md (§14 import shapes):
    // 1. ST-legacy v2 envelope with V1 mirrors and private fields,
    // 2. RisuAI-style v3 card with a lorebook, assets, and future fields,
    // 3. flat v1 TavernAI card.
    use crate::card::{
        export::export_character_card, import::CardFileFormat, import::import_character_card,
    };
    use crate::storage::Storage;
    use serde_json::json;
    use std::fs;

    const ST_LEGACY_V2: &str = r#"{
        "spec": "chara_card_v2",
        "spec_version": "2.0",
        "name": "Legacy",
        "description": "Ld",
        "personality": "Lp",
        "first_mes": "Lf",
        "mes_example": "Lm",
        "create_date": "2024-1-1@00h00m00s",
        "chat": "Legacy - 2024-01-01",
        "fav": true,
        "talkativeness": "0.3",
        "data": {
            "name": "Legacy",
            "description": "Ld",
            "personality": "Lp",
            "scenario": "",
            "first_mes": "Lf",
            "mes_example": "Lm",
            "creator_notes": "",
            "system_prompt": "",
            "post_history_instructions": "",
            "alternate_greetings": ["Lg1"],
            "tags": ["legacy"],
            "creator": "author",
            "character_version": "1.0",
            "extensions": { "talkativeness": "0.3", "fav": false, "world": "" }
        }
    }"#;

    const RISU_STYLE_V3: &str = r#"{
        "spec": "chara_card_v3",
        "spec_version": "3.0",
        "data": {
            "name": "Risu",
            "description": "d",
            "personality": "p",
            "scenario": "s",
            "first_mes": "fm",
            "alternate_greetings": [],
            "mes_example": "",
            "system_prompt": "",
            "post_history_instructions": "",
            "creator_notes": "cn",
            "tags": [],
            "creator": "",
            "character_version": "",
            "character_book": {
                "name": "Lore",
                "entries": [
                    {
                        "keys": ["k"],
                        "content": "c",
                        "enabled": true,
                        "insertion_order": 1,
                        "use_regex": true,
                        "extensions": {}
                    }
                ]
            },
            "assets": [{ "type": "icon", "uri": "ccdefault:", "name": "main", "ext": "png" }],
            "unknown_future_field": { "x": 1 },
            "creation_date": 1700000000,
            "extensions": { "depth_prompt": { "prompt": "dp", "depth": 4, "role": "system" } }
        }
    }"#;

    const FLAT_V1: &str = r#"{
        "name": "Old",
        "description": "od",
        "personality": "op",
        "scenario": "os",
        "first_mes": "of",
        "mes_example": "<START>\n{{user}}: hi\n{{char}}: yo"
    }"#;

    fn roundtrip(storage: &Storage, card: &str) -> serde_json::Value {
        let imported =
            import_character_card(storage, card.as_bytes(), CardFileFormat::Json).unwrap();
        let export_path = storage
            .root_dir()
            .join(format!("{}.json", imported.character_id));
        export_character_card(
            storage,
            &imported.character_id,
            CardFileFormat::Json,
            &export_path,
        )
        .unwrap();
        serde_json::from_slice(&fs::read(&export_path).unwrap()).unwrap()
    }

    #[test]
    fn ecosystem_st_legacy_v2_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();
        let exported = roundtrip(&storage, ST_LEGACY_V2);

        // Envelope is upgraded to v3; name and segments round-trip.
        assert_eq!(exported["spec"], json!("chara_card_v3"));
        assert_eq!(exported["spec_version"], json!("3.0"));
        assert_eq!(exported["data"]["name"], json!("Legacy"));
        assert_eq!(exported["data"]["description"], json!("Ld"));
        assert_eq!(exported["data"]["personality"], json!("Lp"));
        assert_eq!(exported["data"]["first_mes"], json!("Lf"));
        assert_eq!(exported["data"]["alternate_greetings"], json!(["Lg1"]));
        // Unknown extensions survive; private fields are stripped.
        assert_eq!(
            exported["data"]["extensions"]["talkativeness"],
            json!("0.3")
        );
        assert_eq!(exported["data"]["extensions"]["world"], json!(""));
        assert!(exported["data"]["extensions"].get("fav").is_none());
        assert!(exported.get("chat").is_none());
        assert!(exported.get("fav").is_none());
        assert!(exported.get("avatar").is_none());
        // Root-level ST-private metadata that is not private survives.
        assert_eq!(exported["create_date"], json!("2024-1-1@00h00m00s"));
    }

    #[test]
    fn ecosystem_risu_style_v3_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();
        let exported = roundtrip(&storage, RISU_STYLE_V3);

        assert_eq!(exported["spec"], json!("chara_card_v3"));
        assert_eq!(exported["data"]["name"], json!("Risu"));
        // Opaque lorebook, assets, future fields, and depth_prompt survive.
        assert_eq!(exported["data"]["character_book"]["name"], json!("Lore"));
        assert_eq!(
            exported["data"]["character_book"]["entries"][0]["keys"],
            json!(["k"])
        );
        assert_eq!(exported["data"]["assets"][0]["uri"], json!("ccdefault:"));
        assert_eq!(exported["data"]["unknown_future_field"], json!({ "x": 1 }));
        assert_eq!(exported["data"]["creation_date"], json!(1700000000));
        assert_eq!(
            exported["data"]["extensions"]["depth_prompt"],
            json!({ "prompt": "dp", "depth": 4, "role": "system" })
        );
    }

    #[test]
    fn ecosystem_flat_v1_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();

        let imported =
            import_character_card(&storage, FLAT_V1.as_bytes(), CardFileFormat::Json).unwrap();
        let character = storage
            .get_character(&imported.character_id)
            .unwrap()
            .unwrap();
        assert_eq!(character.name, "Old");
        assert_eq!(character.first_message.as_deref(), Some("of"));

        let export_path = storage.root_dir().join("v1.json");
        export_character_card(
            &storage,
            &imported.character_id,
            CardFileFormat::Json,
            &export_path,
        )
        .unwrap();
        let exported: serde_json::Value =
            serde_json::from_slice(&fs::read(&export_path).unwrap()).unwrap();

        // v1 fields are promoted into the v3 data envelope verbatim.
        assert_eq!(exported["spec"], json!("chara_card_v3"));
        assert_eq!(exported["data"]["description"], json!("od"));
        assert_eq!(exported["data"]["personality"], json!("op"));
        assert_eq!(exported["data"]["scenario"], json!("os"));
        assert_eq!(exported["data"]["first_mes"], json!("of"));
        // Example dialogue blocks survive through the promoted mes_example.
        assert_eq!(
            exported["data"]["mes_example"],
            json!("<START>\n{{user}}: hi\n{{char}}: yo")
        );
    }
}
