use super::core::KeveraCore;
use crate::error::CoreError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScanReportView {
    pub scanned_messages: usize,
    pub materialized_images: usize,
    pub failed_images: usize,
}

impl From<crate::storage::album::ScanReport> for ScanReportView {
    fn from(r: crate::storage::album::ScanReport) -> Self {
        Self {
            scanned_messages: r.scanned_messages,
            materialized_images: r.materialized_images,
            failed_images: r.failed_images,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumBucketView {
    pub character_id: Option<String>,
    pub character_name: String,
    pub cover_asset_id: String,
    pub photo_count: u32,
    pub latest_photo_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumPhotoView {
    pub asset_id: String,
    pub conversation_id: String,
    pub message_id: String,
    pub taken_at_ms: i64,
    pub display_title: String,
    pub prompt: Option<String>,
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
    pub is_favorite: bool,
}

impl From<crate::storage::album::AlbumBucket> for AlbumBucketView {
    fn from(bucket: crate::storage::album::AlbumBucket) -> Self {
        Self {
            character_id: bucket.character_id,
            character_name: bucket.character_name,
            cover_asset_id: bucket.cover_asset_id,
            photo_count: bucket.photo_count,
            latest_photo_at_ms: bucket.latest_photo_at_ms,
        }
    }
}

impl From<crate::storage::album::AlbumPhoto> for AlbumPhotoView {
    fn from(photo: crate::storage::album::AlbumPhoto) -> Self {
        Self {
            asset_id: photo.asset_id,
            conversation_id: photo.conversation_id,
            message_id: photo.message_id,
            taken_at_ms: photo.taken_at_ms,
            display_title: photo.display_title,
            prompt: photo.prompt,
            width: photo.width,
            height: photo.height,
            byte_size: photo.byte_size,
            is_favorite: photo.is_favorite,
        }
    }
}

impl KeveraCore {
    pub fn album_buckets(&self) -> Result<Vec<AlbumBucketView>, CoreError> {
        let buckets = self.inner.storage.album_buckets()?;
        Ok(buckets.into_iter().map(Into::into).collect())
    }

    pub fn album_favorite_bucket(&self) -> Result<Option<AlbumBucketView>, CoreError> {
        let bucket = self.inner.storage.album_favorite_bucket()?;
        Ok(bucket.map(Into::into))
    }

    pub fn album_photos(
        &self,
        character_id: Option<String>,
    ) -> Result<Vec<AlbumPhotoView>, CoreError> {
        let photos = self.inner.storage.album_photos(character_id.as_deref())?;
        Ok(photos.into_iter().map(Into::into).collect())
    }

    pub fn album_favorite_photos(&self) -> Result<Vec<AlbumPhotoView>, CoreError> {
        let photos = self.inner.storage.album_favorite_photos()?;
        Ok(photos.into_iter().map(Into::into).collect())
    }

    pub fn set_album_asset_favorite(
        &self,
        asset_id: String,
        favorite: bool,
    ) -> Result<(), CoreError> {
        self.inner
            .storage
            .set_album_asset_favorite(&asset_id, favorite)
    }

    pub fn set_album_asset_hidden(&self, asset_id: String, hidden: bool) -> Result<(), CoreError> {
        self.inner.storage.set_album_asset_hidden(&asset_id, hidden)
    }

    pub fn scan_unmaterialized_tool_images(&self) -> Result<ScanReportView, CoreError> {
        let report = self.inner.storage.scan_unmaterialized_tool_images()?;
        Ok(report.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::conversations::MessagePartKindView;
    use crate::domain::MessagePart;

    #[test]
    fn album_api_roundtrip_and_photo_loader() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();

        let buckets = core.album_buckets().unwrap();
        assert!(buckets.is_empty());

        let photos = core.album_photos(None).unwrap();
        assert!(photos.is_empty());

        let report = core.scan_unmaterialized_tool_images().unwrap();
        assert_eq!(report.materialized_images, 0);
    }

    #[test]
    fn chat_tool_images_display_and_enter_album_after_continue_and_reopen() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_string_lossy().into_owned(), false).unwrap();
        let storage = &core.inner.storage;
        let conversation = storage.create_conversation("Images").unwrap();
        let first = storage
            .start_generation(&conversation.id, "image", &[], "mock")
            .unwrap();
        let mut ids = Vec::new();
        for round in 0..2 {
            let generation_id = if round == 0 {
                first.generation_id.clone()
            } else {
                storage
                    .prepare_continue_assistant_stage_a(
                        &conversation.id,
                        &first.assistant_message_id,
                        "mock",
                    )
                    .unwrap()
                    .generation_id
            };
            let attachment = crate::asset::materialize_image_bytes(
                storage.asset_store(),
                crate::asset::tests::MIN_PNG,
            )
            .unwrap();
            ids.push(attachment.attachment_id.clone());
            storage
                .finish_generation(
                    &generation_id,
                    &first.assistant_message_id,
                    crate::domain::GenerationStatus::Completed,
                    &[
                        MessagePart::Text {
                            text: format!("round {round}"),
                        },
                        MessagePart::ToolResult {
                            call_id: format!("call-{round}"),
                            name: "generate_image".into(),
                            result: crate::tool::ToolResult::Success {
                                output: serde_json::json!({}),
                                attachments: vec![attachment],
                            },
                        },
                    ],
                    None,
                )
                .unwrap();
            let messages = core.load_messages(conversation.id.clone()).unwrap();
            let assistant = messages
                .iter()
                .find(|message| message.id == first.assistant_message_id)
                .unwrap();
            let images: Vec<_> = assistant
                .parts
                .iter()
                .filter(|part| part.kind == MessagePartKindView::Image)
                .collect();
            assert_eq!(images.len(), ids.len());
            for (image, id) in images.iter().zip(&ids) {
                assert_eq!(image.asset_id.as_ref(), Some(id));
                assert!(std::path::Path::new(image.reference.as_ref().unwrap()).is_file());
            }
            assert_eq!(core.album_photos(None).unwrap().len(), ids.len());
        }
        drop(core);
        let reopened = KeveraCore::open(temp.path().to_string_lossy().into_owned(), false).unwrap();
        let messages = reopened.load_messages(conversation.id).unwrap();
        let assistant = messages
            .iter()
            .find(|message| message.id == first.assistant_message_id)
            .unwrap();
        assert_eq!(
            assistant
                .parts
                .iter()
                .filter(|part| part.kind == MessagePartKindView::Image)
                .count(),
            2
        );
        assert_eq!(reopened.album_photos(None).unwrap().len(), 2);
    }
}
