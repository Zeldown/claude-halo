use std::path::Path;

use base64::Engine as _;
use serde::Deserialize;
use serde_json::{json, Value};

const MAX_BYTES: u64 = 5 * 1024 * 1024;
const MAX_COUNT: usize = 20;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Image {
	pub media_type: String,
	pub data: String,
}

fn media_type(bytes: &[u8]) -> Option<&'static str> {
	if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
		Some("image/png")
	} else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
		Some("image/jpeg")
	} else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
		Some("image/gif")
	} else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
		Some("image/webp")
	} else {
		None
	}
}

pub fn content(text: &str, images: &[Image]) -> Option<Value> {
	if images.is_empty() {
		return Some(Value::String(text.to_owned()));
	}
	if images.len() > MAX_COUNT {
		return None;
	}
	let mut blocks = Vec::with_capacity(images.len() + 1);
	for image in images {
		let bytes = base64::engine::general_purpose::STANDARD.decode(&image.data).ok()?;
		if bytes.len() as u64 > MAX_BYTES || media_type(&bytes) != Some(image.media_type.as_str()) {
			return None;
		}
		blocks.push(json!({ "type": "image", "source": { "type": "base64", "media_type": image.media_type, "data": image.data } }));
	}
	if !text.trim().is_empty() {
		blocks.push(json!({ "type": "text", "text": text }));
	}
	Some(Value::Array(blocks))
}

fn read(path: &Path) -> Value {
	let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
	let Some(metadata) = std::fs::metadata(path).ok().filter(|metadata| metadata.is_file()) else {
		return json!({ "name": name, "error": "format" });
	};
	if metadata.len() > MAX_BYTES {
		return json!({ "name": name, "error": "size" });
	}
	let Some((kind, bytes)) = std::fs::read(path).ok().and_then(|bytes| Some((media_type(&bytes)?, bytes))) else {
		return json!({ "name": name, "error": "format" });
	};
	json!({ "name": name, "mediaType": kind, "data": base64::engine::general_purpose::STANDARD.encode(bytes) })
}

#[tauri::command]
pub fn launcher_clipboard_images() -> Vec<Value> {
	crate::native::clipboard_files().iter().map(|path| read(path)).collect()
}

#[cfg(test)]
mod tests {
	use base64::Engine as _;

	use super::{content, read, Image};

	const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];

	fn image(media_type: &str, bytes: &[u8]) -> Image {
		Image { media_type: media_type.to_owned(), data: base64::engine::general_purpose::STANDARD.encode(bytes) }
	}

	#[test]
	fn a_message_without_images_stays_plain_text() {
		assert_eq!(content("hello", &[]).unwrap(), "hello");
	}

	#[test]
	fn images_come_before_the_text_as_base64_blocks() {
		let message = content("what is this?", &[image("image/png", PNG)]).unwrap();
		assert_eq!(message[0]["type"], "image");
		assert_eq!(message[0]["source"]["media_type"], "image/png");
		assert_eq!(message[1]["text"], "what is this?");
		assert_eq!(content("  ", &[image("image/png", PNG)]).unwrap().as_array().unwrap().len(), 1);
	}

	#[test]
	fn a_wrong_type_too_many_images_or_a_large_image_is_refused() {
		assert!(content("x", &[image("image/jpeg", PNG)]).is_none());
		assert!(content("x", &[image("image/png", b"not an image")]).is_none());
		assert!(content("x", &vec![image("image/png", PNG); 21]).is_none());
		let mut large = PNG.to_vec();
		large.resize(5 * 1024 * 1024 + 1, 0);
		assert!(content("x", &[image("image/png", &large)]).is_none());
	}

	#[test]
	fn a_copied_file_is_read_by_its_content() {
		let folder = tempfile::tempdir().unwrap();
		let picture = folder.path().join("capture.webp");
		let mut webp = b"RIFF\0\0\0\0WEBPVP8 ".to_vec();
		webp.extend([0; 8]);
		std::fs::write(&picture, &webp).unwrap();
		let text = folder.path().join("notes.png");
		std::fs::write(&text, "plain text").unwrap();
		assert_eq!(read(&picture)["mediaType"], "image/webp");
		assert_eq!(read(&text)["error"], "format");
		assert_eq!(read(folder.path())["error"], "format");
	}
}