use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// FNV-1a 64-bit: быстрый детерминированный хеш для идентификатора сборки.
fn fnv1a(hash: &mut u64, bytes: &[u8]) {
    for &byte in bytes {
        *hash ^= byte as u64;
        *hash = hash.wrapping_mul(0x100_0000_01b3);
    }
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

/// Считает идентификатор сборки по содержимому исходников, Cargo-манифеста,
/// build.rs и ресурсов. Любая корректировка этих файлов меняет идентификатор.
fn compute_build_id() -> String {
    let mut files: Vec<PathBuf> = vec![
        PathBuf::from("Cargo.toml"),
        PathBuf::from("Cargo.lock"),
        PathBuf::from("build.rs"),
        PathBuf::from("assets/icon.ico"),
        PathBuf::from("assets/app.manifest"),
    ];
    collect_rs_files(Path::new("src"), &mut files);
    files.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));

    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for path in &files {
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        let normalized = path.to_string_lossy().replace('\\', "/");
        fnv1a(&mut hash, normalized.as_bytes());
        fnv1a(&mut hash, &[0]);
        fnv1a(&mut hash, &(bytes.len() as u64).to_le_bytes());
        fnv1a(&mut hash, &bytes);
        fnv1a(&mut hash, &[0xff]);
    }

    // Смешиваем старшие и младшие 32 бита, чтобы все 8 hex-цифр зависели от хеша.
    let folded = ((hash >> 32) as u32) ^ (hash as u32);
    format!("{folded:08x}")
}

fn parse_version(version: &str) -> (u16, u16, u16) {
    let core = version.split(['-', '+']).next().unwrap_or(version).trim();
    let mut parts = core.split('.');
    let mut next = |name: &str| -> u16 {
        parts
            .next()
            .and_then(|part| part.parse::<u16>().ok())
            .unwrap_or_else(|| panic!("Некорректная версия в Cargo.toml ({name}): {version:?}"))
    };
    let major = next("major");
    let minor = next("minor");
    let patch = next("patch");
    (major, minor, patch)
}

fn main() {
    // build.rs должен перезапускаться при изменении любого исходника или ресурса,
    // чтобы идентификатор сборки всегда соответствовал актуальному содержимому.
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=Cargo.lock");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    // Явно перечисляем исходники: Cargo будет следить за каждым файлом.
    let mut source_files = Vec::new();
    collect_rs_files(Path::new("src"), &mut source_files);
    for file in &source_files {
        println!("cargo:rerun-if-changed={}", file.display());
    }

    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION не задан");
    let (major, minor, patch) = parse_version(&version);
    let build_id = compute_build_id();
    let full_version = format!("{version}+{build_id}");
    let assembly_version = format!("{major}.{minor}.{patch}.0");

    println!("cargo:rustc-env=HEROBORA_BUILD_ID={build_id}");

    let manifest_template = fs::read_to_string("assets/app.manifest")
        .expect("Не удалось прочитать assets/app.manifest");
    let manifest = manifest_template.replace("{{VERSION}}", &assembly_version);

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    res.set_manifest(&manifest);
    res.set_language(0x0419);
    res.set("ProductName", "Herobora");
    res.set(
        "FileDescription",
        "Herobora - keyboard layout translator for selected text",
    );
    res.set("OriginalFilename", "Herobora.exe");
    res.set("LegalCopyright", "Herobora");
    res.set("FileVersion", &full_version);
    res.set("ProductVersion", &full_version);
    res.set("Comments", &format!("Build {build_id}"));

    let numeric_version = ((major as u64) << 48) | ((minor as u64) << 32) | ((patch as u64) << 16);
    res.set_version_info(winresource::VersionInfo::FILEVERSION, numeric_version);
    res.set_version_info(winresource::VersionInfo::PRODUCTVERSION, numeric_version);
    res.set_version_info(winresource::VersionInfo::FILEOS, 0x0004_0004); // VOS_NT_WINDOWS32
    res.set_version_info(winresource::VersionInfo::FILETYPE, 0x0000_0001); // VFT_APP

    if let Err(error) = res.compile() {
        panic!("Не удалось собрать ресурсы Windows: {error}");
    }
}
