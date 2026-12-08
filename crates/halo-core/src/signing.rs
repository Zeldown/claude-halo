use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use ed25519_compact::{KeyPair, PublicKey as Ed25519Public, Seed, Signature};

const ALGORITHM: &[u8; 2] = b"Ed";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKey {
	id: [u8; 8],
	key: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretKey {
	id: [u8; 8],
	seed: [u8; 32],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureError {
	Malformed,
	WrongKey,
	Invalid,
}

fn payload(text: &str) -> Option<&str> {
	text.lines().map(str::trim).find(|line| !line.is_empty() && !line.starts_with("untrusted comment:"))
}

fn decode(line: &str, size: usize) -> Option<Vec<u8>> {
	let bytes = STANDARD.decode(line).ok()?;
	(bytes.len() == size && bytes[..2] == ALGORITHM[..]).then_some(bytes)
}

impl PublicKey {
	pub fn parse(text: &str) -> Option<PublicKey> {
		let bytes = decode(payload(text)?, 42)?;
		Some(PublicKey { id: bytes[2..10].try_into().ok()?, key: bytes[10..].try_into().ok()? })
	}

	pub fn fingerprint(&self) -> String {
		format!("{:016X}", u64::from_le_bytes(self.id))
	}

	pub fn encoded(&self) -> String {
		let mut bytes = ALGORITHM.to_vec();
		bytes.extend_from_slice(&self.id);
		bytes.extend_from_slice(&self.key);
		STANDARD.encode(bytes)
	}

	pub fn to_file(&self) -> String {
		format!("untrusted comment: minisign public key {}\n{}\n", self.fingerprint(), self.encoded())
	}

	pub fn verify(&self, message: &[u8], signature: &str) -> Result<String, SignatureError> {
		let mut lines = signature.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with("untrusted comment:"));
		let bytes = lines.next().and_then(|line| decode(line, 74)).ok_or(SignatureError::Malformed)?;
		let trusted = lines.next().and_then(|line| line.strip_prefix("trusted comment: ")).ok_or(SignatureError::Malformed)?;
		let global = lines.next().and_then(|line| STANDARD.decode(line).ok()).ok_or(SignatureError::Malformed)?;
		if bytes[2..10] != self.id {
			return Err(SignatureError::WrongKey);
		}
		let key = Ed25519Public::new(self.key);
		let raw = Signature::from_slice(&bytes[10..]).map_err(|_| SignatureError::Malformed)?;
		key.verify(message, &raw).map_err(|_| SignatureError::Invalid)?;
		let mut signed = bytes[10..].to_vec();
		signed.extend_from_slice(trusted.as_bytes());
		let global = Signature::from_slice(&global).map_err(|_| SignatureError::Malformed)?;
		key.verify(&signed, &global).map_err(|_| SignatureError::Invalid)?;
		Ok(trusted.to_owned())
	}
}

impl SecretKey {
	pub fn generate() -> SecretKey {
		let id: [u8; 8] = Seed::generate()[..8].try_into().unwrap_or_default();
		SecretKey { id, seed: *Seed::generate() }
	}

	pub fn parse(text: &str) -> Option<SecretKey> {
		let bytes = decode(payload(text)?, 42)?;
		Some(SecretKey { id: bytes[2..10].try_into().ok()?, seed: bytes[10..].try_into().ok()? })
	}

	pub fn to_file(&self) -> String {
		let mut bytes = ALGORITHM.to_vec();
		bytes.extend_from_slice(&self.id);
		bytes.extend_from_slice(&self.seed);
		format!("untrusted comment: Claude Halo plugin secret key {}\n{}\n", self.public().fingerprint(), STANDARD.encode(bytes))
	}

	pub fn public(&self) -> PublicKey {
		PublicKey { id: self.id, key: *KeyPair::from_seed(Seed::new(self.seed)).pk }
	}

	pub fn sign(&self, message: &[u8], trusted: &str) -> String {
		let pair = KeyPair::from_seed(Seed::new(self.seed));
		let raw = pair.sk.sign(message, None);
		let mut bytes = ALGORITHM.to_vec();
		bytes.extend_from_slice(&self.id);
		bytes.extend_from_slice(raw.as_ref());
		let trusted = trusted.replace(['\r', '\n'], " ");
		let mut signed = raw.to_vec();
		signed.extend_from_slice(trusted.as_bytes());
		let global = pair.sk.sign(&signed, None);
		format!("untrusted comment: signature from Claude Halo secret key\n{}\ntrusted comment: {}\n{}\n", STANDARD.encode(bytes), trusted, STANDARD.encode(global.as_ref()))
	}
}

#[cfg(test)]
mod tests {
	use super::{PublicKey, SecretKey, SignatureError};

	#[test]
	fn a_signature_verifies_only_with_its_key_and_message() {
		let secret = SecretKey::generate();
		let public = PublicKey::parse(&secret.public().to_file()).unwrap();
		assert_eq!(public, secret.public());
		assert_eq!(SecretKey::parse(&secret.to_file()).unwrap(), secret);
		let signature = secret.sign(b"hello", "file:hello.txt");
		assert_eq!(public.verify(b"hello", &signature).unwrap(), "file:hello.txt");
		assert_eq!(public.verify(b"hellO", &signature), Err(SignatureError::Invalid));
		assert_eq!(SecretKey::generate().public().verify(b"hello", &signature), Err(SignatureError::WrongKey));
		let forged = signature.replace("file:hello.txt", "file:other.txt");
		assert_eq!(public.verify(b"hello", &forged), Err(SignatureError::Invalid));
		assert_eq!(public.verify(b"hello", "nonsense"), Err(SignatureError::Malformed));
	}

	#[test]
	fn minisign_public_keys_are_read() {
		let key = PublicKey::parse("untrusted comment: minisign public key 2E4AEDB6B8BBD4B1\nRWSx1Lu4tu1KLsWV6ZoWaCt5Bcg7a+XL8qGhy7tTDN0Mu5nbqWB4/k5X\n").unwrap();
		assert_eq!(key.fingerprint().len(), 16);
		assert!(PublicKey::parse("RWQ=").is_none());
	}
}