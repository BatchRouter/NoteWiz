use super::{directory, is_link, lock, metadata};
use anyhow::{Context, Result, bail, ensure};
use image::{ImageFormat, ImageReader, Limits};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use tempfile::NamedTempFile;

const FILE_LIMIT: usize = 3 * 1024 * 1024;
const VAULT_LIMIT: usize = 20 * 1024 * 1024;

fn image_id(bytes: &[u8]) -> Result<String> {
    ensure!(bytes.len() <= FILE_LIMIT, "Images must be at most 3 MiB");
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let ext = match reader.format() {
        Some(ImageFormat::Png) => "png",
        Some(ImageFormat::Jpeg) => "jpg",
        Some(ImageFormat::Gif) => "gif",
        Some(ImageFormat::WebP) => "webp",
        _ => bail!("Choose a PNG, JPEG, GIF, or WebP image"),
    };
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let (w, h) = reader.into_dimensions()?;
    ensure!(
        w > 0 && h > 0 && w <= 8192 && h <= 8192 && u64::from(w) * u64::from(h) <= 16_000_000,
        "Image exceeds 8192 pixels per side or 16 megapixels"
    );
    Ok(format!("Attachments/{:x}.{ext}", Sha256::digest(bytes)))
}

fn managed(id: &str) -> bool {
    let Some((hash, ext)) = id
        .strip_prefix("Attachments/")
        .and_then(|s| s.split_once('.'))
    else {
        return false;
    };
    hash.len() == 64
        && hash
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        && matches!(ext, "png" | "jpg" | "gif" | "webp")
}

pub fn validate_attachment(id: &str, bytes: &[u8]) -> Result<()> {
    ensure!(
        managed(id) && image_id(bytes)? == id,
        "Image data does not match the attachment name"
    );
    Ok(())
}

fn read_limited(path: &Path) -> Result<Vec<u8>> {
    let m = fs::symlink_metadata(path)?;
    ensure!(m.is_file() && !is_link(&m), "Select a regular image file");
    ensure!(m.len() <= FILE_LIMIT as u64, "Images must be at most 3 MiB");
    let mut bytes = Vec::new();
    File::open(path)?
        .take(FILE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= FILE_LIMIT, "Images must be at most 3 MiB");
    Ok(bytes)
}

fn inspect_folder(root: &Path) -> Result<bool> {
    let Some(meta) = metadata(&root.join("Attachments"))? else {
        return Ok(false);
    };
    ensure!(meta.is_dir() && !is_link(&meta), "Unsafe attachment folder");
    Ok(true)
}

pub fn read_attachment(root: &Path, id: &str) -> Result<Vec<u8>> {
    ensure!(managed(id) && inspect_folder(root)?, "Unknown local image");
    let bytes = read_limited(&root.join(id))?;
    validate_attachment(id, &bytes)?;
    Ok(bytes)
}

pub fn scan_attachments(root: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    ensure!(root.is_dir(), "Vault folder unavailable");
    let mut files = BTreeMap::new();
    if !inspect_folder(root)? {
        return Ok(files);
    }
    let mut total = 0;
    for entry in fs::read_dir(root.join("Attachments"))? {
        let name = entry?.file_name();
        let Some(name) = name.to_str() else { continue };
        let id = format!("Attachments/{name}");
        if !managed(&id) {
            continue;
        }
        let bytes = read_attachment(root, &id)?;
        total += bytes.len();
        ensure!(total <= VAULT_LIMIT, "Images exceed 20 MiB in this vault");
        files.insert(id, bytes);
    }
    Ok(files)
}

pub fn save_attachment(root: &Path, id: &str, bytes: &[u8]) -> Result<()> {
    validate_attachment(id, bytes)?;
    let _guard = lock(root)?;
    let folder = root.join("Attachments");
    directory(&folder)?;
    let dest = root.join(id);
    if metadata(&dest)?.is_some() {
        ensure!(
            read_attachment(root, id)? == bytes,
            "Existing attachment changed"
        );
        return Ok(());
    }
    let total: usize = scan_attachments(root)?.values().map(Vec::len).sum();
    ensure!(
        total + bytes.len() <= VAULT_LIMIT,
        "Images exceed 20 MiB in this vault"
    );
    let mut staged = NamedTempFile::new_in(&folder)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    staged.persist_noclobber(dest)?;
    Ok(())
}

pub fn import_image_bytes(root: &Path, bytes: &[u8]) -> Result<String> {
    let id = image_id(bytes)?;
    save_attachment(root, &id, bytes)?;
    Ok(id)
}

pub fn import_image(root: &Path, path: &Path) -> Result<String> {
    let bytes = read_limited(path).context("Cannot import image")?;
    import_image_bytes(root, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageFormat};

    fn png() -> Result<Vec<u8>> {
        let mut output = Cursor::new(Vec::new());
        DynamicImage::new_rgba8(2, 2).write_to(&mut output, ImageFormat::Png)?;
        Ok(output.into_inner())
    }

    #[test]
    fn immutable_local_images_only() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let root = folder.path();
        let bytes = png()?;
        let id = import_image_bytes(root, &bytes)?;
        save_attachment(root, &id, &bytes)?;
        assert_eq!(scan_attachments(root)?.len(), 1);
        assert_eq!(read_attachment(root, &id)?, bytes);
        for unsafe_path in [
            "Attachments/../secret.png",
            "https://example.org/i.jpg",
            "file:///c:/secret",
        ] {
            assert!(read_attachment(root, unsafe_path).is_err());
            assert!(save_attachment(root, unsafe_path, &bytes).is_err());
        }
        assert!(import_image_bytes(root, b"<svg onload='x'>").is_err());
        assert!(import_image_bytes(root, &vec![0; FILE_LIMIT + 1]).is_err());
        fs::write(root.join(&id), b"replaced")?;
        assert!(read_attachment(root, &id).is_err());
        assert!(save_attachment(root, &id, &bytes).is_err());
        assert!(scan_attachments(root).is_err());
        Ok(())
    }
}
