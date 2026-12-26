//! What the build decides: the version, whether it is a release, the parts of the exported page, and on Windows the
//! icon, version and manifest of the program.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// The files `crates/page/build.mjs` makes, in the order of the fields of `PageParts`.
const PARTS: [(&str, &str); 6] = [
    ("script", "viewer.js"),
    ("wasm_gz", "viewer.wasm.gz"),
    ("style", "style.css"),
    ("fonts", "fonts.css"),
    ("body", "body.html"),
    ("licenses", "licenses.txt"),
];

fn main() {
    println!("cargo:rerun-if-env-changed=INFINIGRAM_RELEASE");
    println!("cargo:rerun-if-env-changed=INFINIGRAM_VERSION");
    let release = env::var("INFINIGRAM_RELEASE").is_ok_and(|v| v == "1");
    let version = env::var("INFINIGRAM_VERSION")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| env::var("CARGO_PKG_VERSION").ok())
        .unwrap_or_default();
    let version = version.strip_prefix('v').unwrap_or(&version).to_owned();
    println!("cargo:rustc-env=APP_VERSION={version}");
    println!("cargo:rustc-env=APP_PACKAGED={}", u8::from(release));

    let here = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets it"));
    page(&here, &out, release);
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows(&here, &out, &version, release);
    }
}

/// Writes `page.rs`, which holds the parts of the exported page if they were built.
fn page(here: &Path, out: &Path, release: bool) {
    let dist = here.join("../page/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    let mut missing = Vec::new();
    for (_, file) in PARTS {
        let path = dist.join(file);
        println!("cargo:rerun-if-changed={}", path.display());
        if !path.is_file() {
            missing.push(file);
        }
    }
    let code = if missing.is_empty() {
        let mut fields = String::new();
        for (field, file) in PARTS {
            let path = dist.join(file);
            let how = if field == "wasm_gz" {
                "include_bytes!"
            } else {
                "include_str!"
            };
            let _ = writeln!(
                fields,
                "    {field}: {how}({:?}),",
                path.display().to_string()
            );
        }
        format!("Some(PageParts {{\n{fields}}})\n")
    } else {
        let what = format!(
            "the parts of the exported page are not built ({}). Run: node rust/crates/page/build.mjs",
            missing.join(", ")
        );
        assert!(!release, "A release cannot be made: {what}");
        println!("cargo:warning=HTML export will not work: {what}");
        "None\n".to_owned()
    };
    fs::write(out.join("page.rs"), code).expect("the build folder can be written");
}

/// The icon, the version and the manifest: awareness of each screen's scale, the current common controls, long paths.
fn windows(here: &Path, out: &Path, version: &str, release: bool) {
    let icon = here.join("../../../build/icon.ico");
    let manifest = here.join("win/app.manifest");
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-changed={}", manifest.display());
    let mut numbers = version
        .split(['-', '+'])
        .next()
        .unwrap_or_default()
        .split('.')
        .map(|n| n.parse::<u16>().unwrap_or(0));
    let numbers: Vec<u16> = (0..4).map(|_| numbers.next().unwrap_or(0)).collect();
    let numbers = format!(
        "{},{},{},{}",
        numbers[0], numbers[1], numbers[2], numbers[3]
    );
    let path = |p: &Path| p.display().to_string().replace('\\', "/");
    // A build to try out says so wherever the system names it, such as in "Open with".
    let name = if release {
        "Infinigram"
    } else {
        "Infinigram Rust preview"
    };
    let script = format!(
        r#"1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Infinigram"
      VALUE "FileDescription", "{name}"
      VALUE "FileVersion", "{version}"
      VALUE "OriginalFilename", "{name}.exe"
      VALUE "ProductName", "{name}"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = path(&icon),
        manifest = path(&manifest),
    );
    let rc = out.join("app.rc");
    fs::write(&rc, script).expect("the build folder can be written");
    let made = embed_resource::compile(&rc, embed_resource::NONE);
    let tests = embed_resource::compile_for_tests(&rc, embed_resource::NONE);
    for result in [made, tests] {
        if let Err(why) = result.manifest_optional() {
            panic!("the Windows resources could not be made: {why}");
        }
    }
    // Where there is no resource compiler the program is built without them, which a release must not be.
    let found = fs::read_dir(out).is_ok_and(|d| {
        d.flatten().any(|f| {
            f.path()
                .extension()
                .is_some_and(|e| e == "lib" || e == "a" || e == "res" || e == "o")
        })
    });
    assert!(
        found || !release,
        "A release cannot be made without a resource compiler for the icon and manifest."
    );
}
