use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

const HASH_INPUT_SEPARATOR: u8 = 0;
const FILE_INPUT_SEPARATOR: u8 = 0xff;
const EMBEDDED_DIRECTORIES: &[&str] = &[
    ".cargo",
    "src",
    "cargo-octet",
    "crates/octet-architecture-ir",
    "crates/octet-lint-metadata",
    "crates/octet-standards",
    "crates/octet-merge-rail",
    "LICENSES",
    "standards/clippy-restrictions/generated",
    "standards/compiler-architecture-ir/contracts",
    "standards/effect-closure/generated",
    "standards/nominal-domains/generated",
    "standards/proof-imports/generated",
    "standards/strict-profiles/generated",
    "vendor/cargo",
    "vendor/sources/artifact",
];

fn main() -> Result<(), String> {
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or_else(|| "missing CARGO_MANIFEST_DIR".to_owned())?);
    let repo_root = manifest_dir
        .parent()
        .ok_or_else(|| format!("cargo-octet manifest dir `{}` has no parent", manifest_dir.display()))?
        .to_path_buf();

    let mut files = Vec::new();
    collect_file(&repo_root.join("Cargo.toml"), Path::new("Cargo.toml"), &mut files);
    collect_file(&repo_root.join("Cargo.lock"), Path::new("Cargo.lock"), &mut files);
    collect_file(&repo_root.join("build.rs"), Path::new("build.rs"), &mut files);
    collect_file(&repo_root.join("rust-toolchain.toml"), Path::new("rust-toolchain.toml"), &mut files);
    for relative in [
        "LICENSE-APACHE",
        "LICENSE-MIT",
        "NOTICE",
        "README.md",
        "THIRD_PARTY_NOTICES.md",
    ] {
        let path = repo_root.join(relative);
        if path.is_file() {
            collect_file(&path, Path::new(relative), &mut files);
        }
    }
    for relative in EMBEDDED_DIRECTORIES {
        let path = repo_root.join(relative);
        // The filtered source used by some Nix checks intentionally omits
        // legal files; the full package source includes them.
        if *relative == "LICENSES" && !path.is_dir() {
            continue;
        }
        collect_dir(&path, Path::new(relative), &mut files)?;
    }
    files.sort_by(|left, right| left.0.cmp(&right.0));

    let mut hasher = blake3::Hasher::new();
    for (relative, absolute) in &files {
        let bytes = fs::read(absolute).map_err(|error| format!("read {}: {error}", absolute.display()))?;
        hasher.update(relative.as_bytes());
        hasher.update(&[HASH_INPUT_SEPARATOR]);
        hasher.update(&bytes);
        hasher.update(&[FILE_INPUT_SEPARATOR]);
    }
    let hash = hasher.finalize().to_hex().to_string();

    let out_dir = env::var_os("OUT_DIR").ok_or_else(|| "missing OUT_DIR".to_owned())?;
    let out_path = PathBuf::from(out_dir).join("embedded_source.rs");
    let mut generated = String::new();
    writeln!(&mut generated, "pub const EMBEDDED_SOURCE_HASH: &str = {hash:?};")
        .map_err(|error| format!("format embedded source hash: {error}"))?;
    generated.push_str("pub const EMBEDDED_SOURCE_FILES: &[(&str, &[u8])] = &[\n");
    for (relative, absolute) in &files {
        let absolute_display = absolute.display().to_string();
        writeln!(&mut generated, "    ({relative:?}, include_bytes!({absolute_display:?}) as &[u8]),")
            .map_err(|error| format!("format embedded source entry: {error}"))?;
    }
    generated.push_str("];\n");
    fs::write(&out_path, generated).map_err(|error| format!("write {}: {error}", out_path.display()))?;

    println!("cargo:rerun-if-changed={}", repo_root.join("Cargo.toml").display());
    println!("cargo:rerun-if-changed={}", repo_root.join("Cargo.lock").display());
    println!("cargo:rerun-if-changed={}", repo_root.join("build.rs").display());
    println!("cargo:rerun-if-changed={}", repo_root.join("rust-toolchain.toml").display());
    for relative in [
        "LICENSE-APACHE",
        "LICENSE-MIT",
        "NOTICE",
        "README.md",
        "THIRD_PARTY_NOTICES.md",
    ] {
        println!("cargo:rerun-if-changed={}", repo_root.join(relative).display());
    }
    for relative in EMBEDDED_DIRECTORIES {
        println!("cargo:rerun-if-changed={}", repo_root.join(relative).display());
    }
    Ok(())
}

fn collect_dir(root: &Path, relative_root: &Path, files: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    for entry in fs::read_dir(root).map_err(|error| format!("read {}: {error}", root.display()))? {
        let entry = entry.map_err(|error| format!("dir entry under {}: {error}", root.display()))?;
        let entry_path = entry.path();
        let relative = relative_root.join(entry.file_name());
        if entry
            .file_type()
            .map_err(|error| format!("file type for {}: {error}", entry_path.display()))?
            .is_dir()
        {
            collect_dir(&entry_path, &relative, files)?;
        } else {
            collect_file(&entry_path, &relative, files);
        }
    }
    Ok(())
}

fn collect_file(path: &Path, relative: &Path, files: &mut Vec<(String, PathBuf)>) {
    files.push((relative.to_string_lossy().replace('\\', "/"), path.to_path_buf()));
}
