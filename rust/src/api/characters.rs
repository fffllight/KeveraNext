use super::core::KeveraCore;
use crate::{
    error::CoreError,
    prompt::{Character, Persona},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterView {
    pub id: String,
    pub name: String,
    pub definition: String,
    pub first_message: Option<String>,
    pub alternate_greetings: Vec<String>,
    pub card_image_asset_id: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonaView {
    pub id: String,
    pub name: String,
    pub content: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

impl From<Character> for CharacterView {
    fn from(value: Character) -> Self {
        Self {
            id: value.id,
            name: value.name,
            definition: value.definition,
            first_message: value.first_message,
            alternate_greetings: value.alternate_greetings,
            card_image_asset_id: value.card_image_asset_id,
            created_at_ms: value.created_at_ms,
            updated_at_ms: value.updated_at_ms,
        }
    }
}

impl From<Persona> for PersonaView {
    fn from(value: Persona) -> Self {
        Self {
            id: value.id,
            name: value.name,
            content: value.content,
            created_at_ms: value.created_at_ms,
            updated_at_ms: value.updated_at_ms,
        }
    }
}

impl KeveraCore {
    pub fn create_character(
        &self,
        name: String,
        definition: String,
    ) -> Result<CharacterView, CoreError> {
        self.inner
            .storage
            .create_character(&name, &definition)
            .map(Into::into)
    }

    pub fn list_characters(&self) -> Result<Vec<CharacterView>, CoreError> {
        self.inner
            .storage
            .list_characters()
            .map(|items| items.into_iter().map(Into::into).collect())
    }

    pub fn get_character(&self, id: String) -> Result<Option<CharacterView>, CoreError> {
        self.inner
            .storage
            .get_character(&id)
            .map(|opt| opt.map(Into::into))
    }

    pub fn duplicate_character(&self, id: String) -> Result<CharacterView, CoreError> {
        self.inner.storage.duplicate_character(&id).map(Into::into)
    }

    pub fn delete_character(&self, id: String) -> Result<(), CoreError> {
        self.inner.storage.delete_character(&id)
    }

    /// Imports a character card from raw JSON or PNG bytes. The container
    /// format is detected from the PNG magic bytes, so callers do not need to
    /// know (or guess from file extensions) which format they are holding.
    pub fn import_character_card(&self, bytes: Vec<u8>) -> Result<CharacterView, CoreError> {
        let card_format = if bytes.starts_with(&crate::card::png_text::PNG_SIGNATURE) {
            crate::card::import::CardFileFormat::Png
        } else {
            crate::card::import::CardFileFormat::Json
        };
        let result =
            crate::card::import::import_character_card(&self.inner.storage, &bytes, card_format)?;
        let character = self
            .inner
            .storage
            .get_character(&result.character_id)?
            .ok_or_else(|| CoreError::not_found("Imported character could not be found."))?;
        Ok(character.into())
    }

    pub fn export_character_card(
        &self,
        id: String,
        format: String,
        dest_path: String,
    ) -> Result<(), CoreError> {
        let card_format = match format.to_ascii_lowercase().trim() {
            "png" | ".png" | "image/png" => crate::card::import::CardFileFormat::Png,
            "json" | ".json" | "application/json" => crate::card::import::CardFileFormat::Json,
            other => {
                return Err(CoreError::invalid_input(format!(
                    "Unsupported card format '{other}', expected JSON or PNG"
                )));
            }
        };
        crate::card::export::export_character_card(
            &self.inner.storage,
            &id,
            card_format,
            std::path::Path::new(&dest_path),
        )
    }

    pub fn create_persona(&self, name: String, content: String) -> Result<PersonaView, CoreError> {
        self.inner
            .storage
            .create_persona(&name, &content)
            .map(Into::into)
    }

    pub fn list_personas(&self) -> Result<Vec<PersonaView>, CoreError> {
        self.inner
            .storage
            .list_personas()
            .map(|items| items.into_iter().map(Into::into).collect())
    }

    pub fn update_persona(
        &self,
        id: String,
        name: String,
        content: String,
    ) -> Result<PersonaView, CoreError> {
        self.inner
            .storage
            .update_persona(&id, &name, &content)
            .map(Into::into)
    }

    pub fn duplicate_persona(&self, id: String) -> Result<PersonaView, CoreError> {
        self.inner.storage.duplicate_persona(&id).map(Into::into)
    }

    pub fn delete_persona(&self, id: String) -> Result<(), CoreError> {
        self.inner.storage.delete_persona(&id)
    }
}
