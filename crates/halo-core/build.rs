use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
	let directory = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest dir")).join("..").join("..").join("ui").join("locales");
	println!("cargo:rerun-if-changed={}", directory.display());
	let mut entries: Vec<(String, PathBuf)> = fs::read_dir(&directory)
		.expect("ui/locales")
		.flatten()
		.map(|entry| entry.path())
		.filter(|path| path.extension().and_then(|extension| extension.to_str()) == Some("json"))
		.filter_map(|path| path.file_stem().and_then(|stem| stem.to_str()).map(|stem| (stem.to_owned(), path.clone())))
		.collect();
	entries.sort();
	let mut code = String::from("pub const LOCALES: &[(&str, &str)] = &[\n");
	for (language, path) in entries {
		println!("cargo:rerun-if-changed={}", path.display());
		code.push_str(&format!("\t({language:?}, include_str!({:?})),\n", fs::canonicalize(&path).expect("locale path")));
	}
	code.push_str("];\n");
	fs::write(PathBuf::from(env::var("OUT_DIR").expect("out dir")).join("locales.rs"), code).expect("write locales.rs");
}