use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use halo_core::signing::{PublicKey, SecretKey};
use sha2::{Digest, Sha256};

pub const EXTENSION: &str = "haloplugin";
pub const DIGESTS: &str = "MANIFEST.sha256";
pub const SIGNATURE: &str = "MANIFEST.sig";
pub const PUBLISHER: &str = "publisher.key";
pub const ROTATION: &str = "publisher.rotation";
const META: [&str; 4] = [DIGESTS, SIGNATURE, PUBLISHER, ROTATION];

#[derive(Debug, Clone)]
pub struct Signer {
	pub key: PublicKey,
	rotation: Option<String>,
}

fn hex(bytes: &[u8]) -> String {
	bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
	hex(&Sha256::digest(bytes))
}

fn files(root: &Path, directory: &Path, found: &mut Vec<String>) -> io::Result<()> {
	for entry in fs::read_dir(directory)?.flatten() {
		let path = entry.path();
		if path.is_dir() {
			files(root, &path, found)?;
		} else if let Ok(relative) = path.strip_prefix(root) {
			found.push(relative.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"));
		}
	}
	Ok(())
}

fn digests(root: &Path) -> Result<BTreeMap<String, String>, String> {
	let mut found = Vec::new();
	files(root, root, &mut found).map_err(|error| error.to_string())?;
	found
		.into_iter()
		.filter(|name| !META.contains(&name.as_str()) && !name.ends_with(".haloplugin"))
		.map(|name| {
			let bytes = fs::read(root.join(&name)).map_err(|error| error.to_string())?;
			Ok((name, sha256_bytes(&bytes)))
		})
		.collect()
}

fn listing(digests: &BTreeMap<String, String>) -> String {
	digests.iter().map(|(name, digest)| format!("{digest}  {name}\n")).collect()
}

pub fn verify(root: &Path) -> Result<Option<Signer>, String> {
	let present: Vec<bool> = [DIGESTS, SIGNATURE, PUBLISHER].iter().map(|name| root.join(name).is_file()).collect();
	if present.iter().all(|exists| !exists) {
		return Ok(None);
	}
	if present.iter().any(|exists| !exists) {
		return Err("signature".to_owned());
	}
	let read = |name: &str| fs::read_to_string(root.join(name)).map_err(|error| error.to_string());
	let key = PublicKey::parse(&read(PUBLISHER)?).ok_or("publisher.key")?;
	let listed = read(DIGESTS)?;
	key.verify(listed.as_bytes(), &read(SIGNATURE)?).map_err(|_| "signature".to_owned())?;
	if listed != listing(&digests(root)?) {
		return Err("sha256".to_owned());
	}
	let rotation = root.join(ROTATION).is_file().then(|| read(ROTATION)).transpose()?;
	Ok(Some(Signer { key, rotation }))
}

pub fn trust(pinned: Option<&str>, signer: Option<&Signer>) -> Result<(), String> {
	let Some(pinned) = pinned.and_then(PublicKey::parse) else {
		return Ok(());
	};
	let Some(signer) = signer else {
		return Err("unsigned".to_owned());
	};
	if signer.key == pinned {
		return Ok(());
	}
	let rotated = signer.rotation.as_deref().is_some_and(|rotation| pinned.verify(signer.key.encoded().as_bytes(), rotation).is_ok());
	if rotated {
		Ok(())
	} else {
		Err("key".to_owned())
	}
}

pub fn rotate(previous: &SecretKey, next: &PublicKey) -> String {
	previous.sign(next.encoded().as_bytes(), &format!("rotation to {}", next.fingerprint()))
}

pub fn pack(directory: &Path, secret: &SecretKey, rotation: Option<&str>, output: &Path) -> Result<PathBuf, String> {
	let manifest = crate::plugins::load_manifest(directory)?;
	let listed = listing(&digests(directory)?);
	let signature = secret.sign(listed.as_bytes(), &format!("{} {}", manifest.id, manifest.version));
	let target = if output.is_dir() { output.join(format!("{}-{}.{EXTENSION}", manifest.id, manifest.version)) } else { output.to_path_buf() };
	let file = File::create(&target).map_err(|error| error.to_string())?;
	let mut zip = zip::ZipWriter::new(file);
	let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
	let mut add = |name: &str, bytes: &[u8]| -> Result<(), String> {
		zip.start_file(name, options).map_err(|error| error.to_string())?;
		zip.write_all(bytes).map_err(|error| error.to_string())
	};
	for name in digests(directory)?.keys() {
		add(name, &fs::read(directory.join(name)).map_err(|error| error.to_string())?)?;
	}
	add(DIGESTS, listed.as_bytes())?;
	add(SIGNATURE, signature.as_bytes())?;
	add(PUBLISHER, secret.public().to_file().as_bytes())?;
	if let Some(rotation) = rotation {
		add(ROTATION, rotation.as_bytes())?;
	}
	zip.finish().map_err(|error| error.to_string())?;
	Ok(target)
}

#[cfg(test)]
mod tests {
	use std::fs;

	use halo_core::signing::SecretKey;

	use super::{pack, rotate, trust, verify, PUBLISHER};

	fn plugin(directory: &std::path::Path) {
		fs::create_dir_all(directory.join("locales")).unwrap();
		fs::write(directory.join("halo-plugin.json"), r#"{ "api": 2, "id": "dev.example.pack", "name": "Pack", "version": "1.2.0", "entry": { "command": "pack.exe" } }"#).unwrap();
		fs::write(directory.join("pack.exe"), b"binary").unwrap();
		fs::write(directory.join("locales").join("en.json"), "{}").unwrap();
	}

	fn unpack(archive: &std::path::Path, target: &std::path::Path) {
		zip::ZipArchive::new(fs::File::open(archive).unwrap()).unwrap().extract(target).unwrap();
	}

	#[test]
	fn a_packed_plugin_verifies_and_any_change_is_refused() {
		let folder = tempfile::tempdir().unwrap();
		plugin(folder.path());
		assert!(verify(folder.path()).unwrap().is_none());
		let secret = SecretKey::generate();
		let output = tempfile::tempdir().unwrap();
		let archive = pack(folder.path(), &secret, None, output.path()).unwrap();
		assert!(archive.ends_with("dev.example.pack-1.2.0.haloplugin"));
		let unpacked = tempfile::tempdir().unwrap();
		unpack(&archive, unpacked.path());
		assert_eq!(verify(unpacked.path()).unwrap().unwrap().key, secret.public());
		fs::write(unpacked.path().join("pack.exe"), b"changed").unwrap();
		assert_eq!(verify(unpacked.path()).unwrap_err(), "sha256");
		fs::write(unpacked.path().join("pack.exe"), b"binary").unwrap();
		fs::write(unpacked.path().join("extra.dll"), b"added").unwrap();
		assert_eq!(verify(unpacked.path()).unwrap_err(), "sha256");
		fs::remove_file(unpacked.path().join("extra.dll")).unwrap();
		fs::write(unpacked.path().join(PUBLISHER), SecretKey::generate().public().to_file()).unwrap();
		assert_eq!(verify(unpacked.path()).unwrap_err(), "signature");
	}

	#[test]
	fn the_pinned_key_changes_only_by_a_signed_rotation() {
		let folder = tempfile::tempdir().unwrap();
		plugin(folder.path());
		let first = SecretKey::generate();
		let second = SecretKey::generate();
		let pinned = first.public().to_file();
		let output = tempfile::tempdir().unwrap();
		let check = |rotation: Option<&str>| {
			let archive = pack(folder.path(), &second, rotation, &output.path().join("p.haloplugin")).unwrap();
			let unpacked = tempfile::tempdir().unwrap();
			unpack(&archive, unpacked.path());
			trust(Some(&pinned), verify(unpacked.path()).unwrap().as_ref())
		};
		assert_eq!(check(None).unwrap_err(), "key");
		assert_eq!(check(Some(&rotate(&SecretKey::generate(), &second.public()))).unwrap_err(), "key");
		assert!(check(Some(&rotate(&first, &second.public()))).is_ok());
		assert_eq!(trust(Some(&pinned), None).unwrap_err(), "unsigned");
		assert!(trust(None, None).is_ok());
	}
}