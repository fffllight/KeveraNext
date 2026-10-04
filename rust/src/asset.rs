use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::CoreError;

pub const MAX_IMAGE_BYTES: u64 = 25 * 1024 * 1024; // 25 MiB
pub const MAX_IMAGE_DIMENSION: u32 = 16384;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetOrigin {
    Upload,
    Generated,
}

impl AssetOrigin {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Upload => "upload",
            Self::Generated => "generated",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub id: String,
    pub mime_type: String,
    pub byte_size: u64,
    pub width: u32,
    pub height: u32,
    pub sha256: String,
    pub relative_path: String,
    pub original_file_name: Option<String>,
    pub created_at_ms: i64,
    pub origin: AssetOrigin,
}

#[derive(Clone, Debug)]
pub struct AssetStore {
    root_dir: PathBuf,
    assets_dir: PathBuf,
}

struct TempFileGuard<'a> {
    path: &'a Path,
    active: bool,
}

impl<'a> TempFileGuard<'a> {
    fn new(path: &'a Path) -> Self {
        Self { path, active: true }
    }

    fn disarm(mut self) {
        self.active = false;
    }
}

impl Drop for TempFileGuard<'_> {
    fn drop(&mut self) {
        if self.active {
            let _ = fs::remove_file(self.path);
        }
    }
}

impl AssetStore {
    pub fn new(root_dir: impl AsRef<Path>) -> Result<Self, CoreError> {
        let root_dir = root_dir.as_ref().to_path_buf();
        let assets_dir = root_dir.join("assets");
        fs::create_dir_all(&assets_dir)
            .map_err(|e| CoreError::storage(format!("could not create assets directory: {e}")))?;
        Ok(Self {
            root_dir,
            assets_dir,
        })
    }

    #[cfg(test)]
    pub fn assets_dir(&self) -> &Path {
        &self.assets_dir
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn import_file(
        &self,
        source_path: impl AsRef<Path>,
        original_file_name: Option<String>,
        origin: AssetOrigin,
    ) -> Result<Asset, CoreError> {
        let source_path = source_path.as_ref();
        if !source_path.exists() {
            return Err(CoreError::invalid_input(format!(
                "Image file does not exist: {}",
                source_path.display()
            )));
        }
        let metadata = fs::metadata(source_path).map_err(|e| {
            CoreError::invalid_input(format!("Could not read image file metadata: {e}"))
        })?;
        if !metadata.is_file() {
            return Err(CoreError::invalid_input(
                "Image path is not a regular file.",
            ));
        }
        let file_len = metadata.len();
        if file_len == 0 {
            return Err(CoreError::invalid_input("Image file cannot be empty."));
        }
        if file_len > MAX_IMAGE_BYTES {
            return Err(CoreError::invalid_input(format!(
                "Image file size ({} bytes) exceeds the limit of {MAX_IMAGE_BYTES} bytes.",
                file_len
            )));
        }

        let mut source_file = File::open(source_path)
            .map_err(|e| CoreError::invalid_input(format!("Could not open image file: {e}")))?;

        let temp_id = Uuid::new_v4().to_string();
        let temp_filename = format!(".tmp_{temp_id}");
        let temp_path = self.assets_dir.join(&temp_filename);
        let guard = TempFileGuard::new(&temp_path);

        let mut temp_file = File::create(&temp_path)
            .map_err(|e| CoreError::storage(format!("could not create temp asset file: {e}")))?;

        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        let mut total_bytes = 0u64;

        loop {
            let read_bytes = source_file
                .read(&mut buffer)
                .map_err(|e| CoreError::invalid_input(format!("Could not read image file: {e}")))?;
            if read_bytes == 0 {
                break;
            }
            total_bytes += read_bytes as u64;
            if total_bytes > MAX_IMAGE_BYTES {
                return Err(CoreError::invalid_input(format!(
                    "Image file size exceeds the limit of {MAX_IMAGE_BYTES} bytes."
                )));
            }
            hasher.update(&buffer[..read_bytes]);
            temp_file
                .write_all(&buffer[..read_bytes])
                .map_err(|e| CoreError::storage(format!("could not write temp asset file: {e}")))?;
        }
        temp_file
            .flush()
            .map_err(|e| CoreError::storage(format!("could not flush temp asset file: {e}")))?;
        drop(temp_file);

        if total_bytes == 0 {
            return Err(CoreError::invalid_input("Image file cannot be empty."));
        }

        let (mime_type, ext) = sniff_image_format(&temp_path)?;

        let dimensions = imagesize::size(&temp_path).map_err(|e| {
            CoreError::invalid_input(format!("Could not read image dimensions: {e}"))
        })?;
        if dimensions.width == 0 || dimensions.height == 0 {
            return Err(CoreError::invalid_input("Image dimensions cannot be zero."));
        }
        if dimensions.width > MAX_IMAGE_DIMENSION as usize
            || dimensions.height > MAX_IMAGE_DIMENSION as usize
        {
            return Err(CoreError::invalid_input(format!(
                "Image dimensions ({}x{}) exceed the maximum supported dimension of {MAX_IMAGE_DIMENSION}x{MAX_IMAGE_DIMENSION}.",
                dimensions.width, dimensions.height
            )));
        }

        let sha256_hex = format!("{:x}", hasher.finalize());
        let asset_id = Uuid::new_v4().to_string();
        let asset_filename = format!("{asset_id}.{ext}");
        let final_path = self.assets_dir.join(&asset_filename);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| CoreError::internal(format!("system clock error: {e}")))?
            .as_millis() as i64;

        fs::rename(&temp_path, &final_path)
            .map_err(|e| CoreError::storage(format!("could not finalize asset file: {e}")))?;
        guard.disarm();

        let relative_path = format!("assets/{asset_filename}");

        Ok(Asset {
            id: asset_id,
            mime_type: mime_type.to_owned(),
            byte_size: total_bytes,
            width: dimensions.width as u32,
            height: dimensions.height as u32,
            sha256: sha256_hex,
            relative_path,
            original_file_name,
            created_at_ms: now,
            origin,
        })
    }

    pub fn import_bytes(
        &self,
        bytes: &[u8],
        original_file_name: Option<String>,
        origin: AssetOrigin,
    ) -> Result<Asset, CoreError> {
        let total_bytes = bytes.len() as u64;
        if total_bytes == 0 {
            return Err(CoreError::invalid_input("Image bytes cannot be empty."));
        }
        if total_bytes > MAX_IMAGE_BYTES {
            return Err(CoreError::invalid_input(format!(
                "Image size ({total_bytes} bytes) exceeds the limit of {MAX_IMAGE_BYTES} bytes."
            )));
        }

        let temp_id = Uuid::new_v4().to_string();
        let temp_filename = format!(".tmp_{temp_id}");
        let temp_path = self.assets_dir.join(&temp_filename);
        let guard = TempFileGuard::new(&temp_path);

        fs::write(&temp_path, bytes)
            .map_err(|e| CoreError::storage(format!("could not write temp asset file: {e}")))?;

        let (mime_type, ext) = sniff_image_format(&temp_path)?;

        let dimensions = imagesize::size(&temp_path).map_err(|e| {
            CoreError::invalid_input(format!("Could not read image dimensions: {e}"))
        })?;
        if dimensions.width == 0 || dimensions.height == 0 {
            return Err(CoreError::invalid_input("Image dimensions cannot be zero."));
        }
        if dimensions.width > MAX_IMAGE_DIMENSION as usize
            || dimensions.height > MAX_IMAGE_DIMENSION as usize
        {
            return Err(CoreError::invalid_input(format!(
                "Image dimensions ({}x{}) exceed the maximum supported dimension of {MAX_IMAGE_DIMENSION}x{MAX_IMAGE_DIMENSION}.",
                dimensions.width, dimensions.height
            )));
        }

        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let sha256_hex = format!("{:x}", hasher.finalize());
        let asset_id = Uuid::new_v4().to_string();
        let asset_filename = format!("{asset_id}.{ext}");
        let final_path = self.assets_dir.join(&asset_filename);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| CoreError::internal(format!("system clock error: {e}")))?
            .as_millis() as i64;

        fs::rename(&temp_path, &final_path)
            .map_err(|e| CoreError::storage(format!("could not finalize asset file: {e}")))?;
        guard.disarm();

        let relative_path = format!("assets/{asset_filename}");

        Ok(Asset {
            id: asset_id,
            mime_type: mime_type.to_owned(),
            byte_size: total_bytes,
            width: dimensions.width as u32,
            height: dimensions.height as u32,
            sha256: sha256_hex,
            relative_path,
            original_file_name,
            created_at_ms: now,
            origin,
        })
    }

    pub fn resolve_path(&self, relative_path: &str) -> Result<PathBuf, CoreError> {
        let file_name = validate_asset_relative_path(relative_path)?;
        let full_path = self.assets_dir.join(file_name);
        if !full_path.exists() || !full_path.is_file() {
            return Err(CoreError::storage(format!(
                "Asset file is missing or unreadable: {}",
                relative_path.trim()
            )));
        }
        Ok(full_path)
    }

    pub fn delete_file(&self, relative_path: &str) -> Result<(), CoreError> {
        let file_name = validate_asset_relative_path(relative_path)?;
        let full_path = self.assets_dir.join(file_name);
        if full_path.exists() {
            fs::remove_file(&full_path)
                .map_err(|e| CoreError::storage(format!("could not delete asset file: {e}")))?;
        }
        Ok(())
    }

    pub(crate) fn delete_untracked_files(
        &self,
        tracked_relative_paths: &HashSet<String>,
    ) -> Result<usize, CoreError> {
        let mut removed = 0;
        for entry in fs::read_dir(&self.assets_dir)
            .map_err(|e| CoreError::storage(format!("could not scan assets directory: {e}")))?
        {
            let entry = entry.map_err(|e| {
                CoreError::storage(format!("could not read assets directory entry: {e}"))
            })?;
            let file_type = entry.file_type().map_err(|e| {
                CoreError::storage(format!("could not inspect assets directory entry: {e}"))
            })?;
            if file_type.is_dir() {
                continue;
            }
            let relative_path = format!("assets/{}", entry.file_name().to_string_lossy());
            if tracked_relative_paths.contains(&relative_path) {
                continue;
            }
            fs::remove_file(entry.path()).map_err(|e| {
                CoreError::storage(format!("could not delete untracked asset file: {e}"))
            })?;
            removed += 1;
        }
        Ok(removed)
    }
}

pub(crate) fn validate_asset_relative_path(relative_path: &str) -> Result<&str, CoreError> {
    let clean_path = relative_path.trim();
    let Some(file_name) = clean_path.strip_prefix("assets/") else {
        return Err(CoreError::invalid_input(
            "Asset path must be inside the assets directory.",
        ));
    };
    if file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name == "."
        || file_name == ".."
    {
        return Err(CoreError::invalid_input("Invalid asset relative path."));
    }
    Ok(file_name)
}

pub(crate) fn sniff_image_format(path: &Path) -> Result<(&'static str, &'static str), CoreError> {
    let mut file = File::open(path).map_err(|e| {
        CoreError::invalid_input(format!("Could not open file to verify header: {e}"))
    })?;
    let mut header = [0u8; 16];
    let n = file
        .read(&mut header)
        .map_err(|e| CoreError::invalid_input(format!("Could not read file header: {e}")))?;
    if n < 4 {
        return Err(CoreError::invalid_input(
            "File is too small to be a valid image.",
        ));
    }

    if header.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Ok(("image/jpeg", "jpg"));
    }
    if header.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Ok(("image/png", "png"));
    }
    if header.starts_with(b"RIFF") && n >= 12 && &header[8..12] == b"WEBP" {
        return Ok(("image/webp", "webp"));
    }
    if header.starts_with(b"GIF87a") || header.starts_with(b"GIF89a") {
        return Ok(("image/gif", "gif"));
    }

    Err(CoreError::invalid_input(
        "Unsupported image format. Only JPEG, PNG, WebP, and GIF images are supported.",
    ))
}

pub fn materialize_image_bytes(
    store: &AssetStore,
    bytes: &[u8],
) -> Result<crate::tool::ToolAttachment, CoreError> {
    let asset = store.import_bytes(bytes, None, AssetOrigin::Generated)?;
    Ok(crate::tool::ToolAttachment {
        attachment_id: asset.id,
        mime_type: asset.mime_type,
        width: asset.width,
        height: asset.height,
        byte_size: asset.byte_size,
        sha256: asset.sha256,
    })
}

pub fn tool_attachment_relative_path(attachment: &crate::tool::ToolAttachment) -> String {
    let extension = match attachment.mime_type.as_str() {
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "png",
    };
    format!("assets/{}.{extension}", attachment.attachment_id)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tempfile::tempdir;

    fn write_test_file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        let mut file = File::create(&path).unwrap();
        file.write_all(bytes).unwrap();
        path
    }

    pub(crate) const MIN_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // PNG magic
        0x00, 0x00, 0x00, 0x0D, // IHDR length
        0x49, 0x48, 0x44, 0x52, // "IHDR"
        0x00, 0x00, 0x00, 0x01, // width: 1
        0x00, 0x00, 0x00, 0x01, // height: 1
        0x08, 0x02, 0x00, 0x00, 0x00, // 8-bit RGB
        0x90, 0x77, 0x53, 0xDE, // CRC
        0x00, 0x00, 0x00, 0x0C, // IDAT length
        0x49, 0x44, 0x41, 0x54, // "IDAT"
        0x08, 0xD7, 0x63, 0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x04, 0x00, 0x01, 0x27, 0x34, 0x27,
        0x0A, // CRC
        0x00, 0x00, 0x00, 0x00, // IEND length
        0x49, 0x45, 0x4E, 0x44, // "IEND"
        0xAE, 0x42, 0x60, 0x82, // CRC
    ];

    pub(crate) const MIN_GIF: &[u8] = &[
        0x47, 0x49, 0x46, 0x38, 0x39, 0x61, // GIF89a
        0x01, 0x00, 0x01, 0x00, // 1x1
        0x80, 0x00, 0x00, // GCT follows
        0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, // palette
        0x2C, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, // image descriptor
        0x02, 0x02, 0x44, 0x01, 0x00, 0x3B, // image data + trailer
    ];

    pub(crate) const MIN_JPEG: &[u8] = &[
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x01, 0x00,
        0x48, 0x00, 0x48, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x08, 0x06, 0x06, 0x07, 0x06,
        0x05, 0x08, 0x07, 0x07, 0x07, 0x09, 0x09, 0x08, 0x0A, 0x0C, 0x14, 0x0D, 0x0C, 0x0B, 0x0B,
        0x0C, 0x19, 0x12, 0x13, 0x0F, 0x14, 0x1D, 0x1A, 0x1F, 0x1E, 0x1D, 0x1A, 0x1C, 0x1C, 0x20,
        0x24, 0x2E, 0x27, 0x20, 0x22, 0x2C, 0x23, 0x1C, 0x1C, 0x28, 0x37, 0x29, 0x2C, 0x30, 0x31,
        0x34, 0x34, 0x34, 0x1F, 0x27, 0x39, 0x3D, 0x38, 0x32, 0x3C, 0x2E, 0x33, 0x34, 0x32, 0xFF,
        0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00, 0xFF, 0xC4, 0x00,
        0x1F, 0x00, 0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B,
        0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0xBF, 0x80, 0xFF, 0xD9,
    ];

    const MIN_WEBP: &[u8] = &[
        0x52, 0x49, 0x46, 0x46, 0x1A, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38,
        0x4C, 0x0E, 0x00, 0x00, 0x00, 0x2F, 0x00, 0x00, 0x00, 0x00, 0x07, 0x10, 0x58, 0x55, 0x5D,
        0x32, 0x1C, 0x00, 0x00,
    ];

    #[test]
    fn imports_png_and_sniffs_correctly() {
        let temp = tempdir().unwrap();
        let store = AssetStore::new(temp.path()).unwrap();
        let src = write_test_file(temp.path(), "test.png", MIN_PNG);

        let asset = store
            .import_file(&src, Some("test.png".to_owned()), AssetOrigin::Upload)
            .unwrap();
        assert_eq!(asset.mime_type, "image/png");
        assert_eq!(asset.width, 1);
        assert_eq!(asset.height, 1);
        assert_eq!(asset.byte_size, MIN_PNG.len() as u64);
        assert!(asset.relative_path.starts_with("assets/"));
        assert!(asset.relative_path.ends_with(".png"));

        let resolved = store.resolve_path(&asset.relative_path).unwrap();
        assert!(resolved.exists());
        assert_eq!(fs::read(&resolved).unwrap(), MIN_PNG);
    }

    #[test]
    fn resolve_and_delete_reject_paths_outside_assets_directory() {
        let temp = tempdir().unwrap();
        let store = AssetStore::new(temp.path()).unwrap();
        let database = temp.path().join("kevera.sqlite3");
        fs::write(&database, b"database").unwrap();

        for path in [
            "kevera.sqlite3",
            "assets/../kevera.sqlite3",
            "assets/sub/file.png",
        ] {
            assert!(store.resolve_path(path).is_err());
            assert!(store.delete_file(path).is_err());
        }
        assert_eq!(fs::read(database).unwrap(), b"database");
    }

    #[test]
    fn imports_png_with_wrong_extension_and_normalizes_to_png() {
        let temp = tempdir().unwrap();
        let store = AssetStore::new(temp.path()).unwrap();
        // File named .jpg but actually PNG content
        let src = write_test_file(temp.path(), "fake.jpg", MIN_PNG);

        let asset = store
            .import_file(&src, Some("fake.jpg".to_owned()), AssetOrigin::Upload)
            .unwrap();
        assert_eq!(asset.mime_type, "image/png");
        assert!(asset.relative_path.ends_with(".png"));
    }

    #[test]
    fn imports_jpeg_correctly() {
        let temp = tempdir().unwrap();
        let store = AssetStore::new(temp.path()).unwrap();
        let src = write_test_file(temp.path(), "test.jpg", MIN_JPEG);

        let asset = store
            .import_file(&src, Some("test.jpg".to_owned()), AssetOrigin::Upload)
            .unwrap();
        assert_eq!(asset.mime_type, "image/jpeg");
        assert_eq!(asset.width, 1);
        assert_eq!(asset.height, 1);
        assert!(asset.relative_path.ends_with(".jpg"));
    }

    #[test]
    fn imports_webp_correctly() {
        let temp = tempdir().unwrap();
        let store = AssetStore::new(temp.path()).unwrap();
        let src = write_test_file(temp.path(), "test.webp", MIN_WEBP);

        let asset = store
            .import_file(&src, Some("test.webp".to_owned()), AssetOrigin::Upload)
            .unwrap();
        assert_eq!(asset.mime_type, "image/webp");
        assert_eq!(asset.width, 1);
        assert_eq!(asset.height, 1);
        assert!(asset.relative_path.ends_with(".webp"));
    }

    #[test]
    fn imports_gif_correctly() {
        let temp = tempdir().unwrap();
        let store = AssetStore::new(temp.path()).unwrap();
        let src = write_test_file(temp.path(), "test.gif", MIN_GIF);

        let asset = store
            .import_file(&src, Some("test.gif".to_owned()), AssetOrigin::Upload)
            .unwrap();
        assert_eq!(asset.mime_type, "image/gif");
        assert_eq!(asset.width, 1);
        assert_eq!(asset.height, 1);
        assert!(asset.relative_path.ends_with(".gif"));
    }

    #[test]
    fn rejects_unsupported_format_and_cleans_up_temp() {
        let temp = tempdir().unwrap();
        let store = AssetStore::new(temp.path()).unwrap();
        let src = write_test_file(
            temp.path(),
            "test.txt",
            b"Hello, this is a plain text file.",
        );

        let result = store.import_file(&src, Some("test.txt".to_owned()), AssetOrigin::Upload);
        assert!(result.is_err());
        // Verify no orphan temp files remain in assets directory
        let files = fs::read_dir(store.assets_dir()).unwrap().count();
        assert_eq!(files, 0);
    }

    #[test]
    fn rejects_empty_file() {
        let temp = tempdir().unwrap();
        let store = AssetStore::new(temp.path()).unwrap();
        let src = write_test_file(temp.path(), "empty.png", b"");

        let result = store.import_file(&src, None, AssetOrigin::Upload);
        assert!(result.is_err());
    }

    #[test]
    fn rejects_missing_file() {
        let temp = tempdir().unwrap();
        let store = AssetStore::new(temp.path()).unwrap();
        let result = store.import_file(
            temp.path().join("non_existent.png"),
            None,
            AssetOrigin::Upload,
        );
        assert!(result.is_err());
    }
}
