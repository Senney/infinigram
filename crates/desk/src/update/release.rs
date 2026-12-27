//! Reads what GitHub says about the releases.

use serde_json::Value;
use std::error::Error;
use std::fmt;

/// Where the app comes from.
pub const REPO: &str = "https://github.com/Senney/infinigram";
/// How many releases one page of the list has.
pub const PER_PAGE: usize = 100;
/// The list of releases, newest first.
pub const FEED: &str = "https://api.github.com/repos/Senney/infinigram/releases?per_page=100";

/// GitHub's answer is not the list or the release that was asked for. The text is for a log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UnreadableRelease;

impl fmt::Display for UnreadableRelease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GitHub gave an answer that could not be read.")
    }
}

impl Error for UnreadableRelease {}

/// The kind of system the app runs on, which decides the file it needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Platform {
    /// The installer is `Infinigram-Setup-X.exe`.
    Windows,
    /// The disk image is `Infinigram-X.dmg`.
    Mac,
    /// Nothing is built for it.
    Linux,
}

impl Platform {
    /// The system this was built for.
    #[must_use]
    pub fn here() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Linux
        }
    }

    fn file_name(self, version: &str) -> Option<String> {
        match self {
            Self::Windows => Some(format!("Infinigram-Setup-{version}.exe")),
            Self::Mac => Some(format!("Infinigram-{version}.dmg")),
            Self::Linux => None,
        }
    }
}

/// A file of a release, which has passed the checks on where it comes from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Asset {
    /// The file name, made from the version.
    pub name: String,
    /// Where to fetch it.
    pub url: String,
    /// Its length in bytes.
    pub size: u64,
    /// Its digest as GitHub lists it, in hexadecimal.
    pub sha256: String,
}

/// One release, as far as this computer cares.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Release {
    /// Without the "v".
    pub version: String,
    /// The page people can download it from.
    pub page: String,
    /// The file for this computer, if there is one.
    pub file: Option<Asset>,
}

/// 1.2.3 is a stable version, and 1.2.4-dev.1798192800000 a dev version made after it.
fn parse(version: &str) -> Option<Vec<u64>> {
    let version = version.strip_prefix('v').unwrap_or(version);
    let number = |digits: &str| {
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .then(|| digits.parse::<u64>().ok())
            .flatten()
    };
    let (main, dev) = match version.split_once("-dev.") {
        Some((main, dev)) => (main, Some(dev)),
        None => (version, None),
    };
    let mut numbers = main.split('.').map(number).collect::<Option<Vec<_>>>()?;
    if numbers.len() != 3 {
        return None;
    }
    if let Some(dev) = dev {
        numbers.push(number(dev)?);
    }
    Some(numbers)
}

/// Stable and dev versions never count as newer than each other, so that nobody is moved from one kind to the other.
#[must_use]
pub fn newer(version: &str, than: &str) -> bool {
    match (parse(version), parse(than)) {
        (Some(numbers), Some(others)) => numbers.len() == others.len() && numbers > others,
        _ => false,
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

/// The newest release for this computer, of the same kind (stable or dev) as the `current` version. A release can have
/// files for only one system, for a while or for good, and then it does not count on the other. Nothing is built for
/// Linux, so there every release counts. Files are only accepted from addresses that start with `from`.
///
/// # Errors
///
/// If `data` is not a list of releases, or one of them cannot be read.
pub fn newest(
    data: &Value,
    platform: Platform,
    current: &str,
    from: Option<&str>,
) -> Result<Option<Release>, UnreadableRelease> {
    let list = data.as_array().ok_or(UnreadableRelease)?;
    let kind = parse(current).map(|numbers| numbers.len());
    let mut best: Option<Release> = None;
    for entry in list {
        if !entry.is_object() || truthy(&entry["draft"]) {
            continue;
        }
        let Some(numbers) = entry["tag_name"].as_str().and_then(parse) else {
            continue;
        };
        // A stable version that is marked as a pre-release on GitHub is held back.
        if Some(numbers.len()) != kind || (truthy(&entry["prerelease"]) && numbers.len() == 3) {
            continue;
        }
        let release = read_release(entry, platform, from)?;
        if (release.file.is_some() || platform == Platform::Linux)
            && best
                .as_ref()
                .is_none_or(|kept| newer(&release.version, &kept.version))
        {
            best = Some(release);
        }
    }
    Ok(best)
}

/// Reads one release. Files are only accepted from `from` (this repository unless said), and only with a checksum.
///
/// # Errors
///
/// If the release is not named after a version.
pub fn read_release(
    entry: &Value,
    platform: Platform,
    from: Option<&str>,
) -> Result<Release, UnreadableRelease> {
    let tag = entry["tag_name"].as_str().unwrap_or("");
    let version = tag.strip_prefix('v').unwrap_or(tag).to_string();
    if parse(&version).is_none() {
        return Err(UnreadableRelease);
    }
    let file = platform.file_name(&version).and_then(|name| {
        let asset = entry["assets"]
            .as_array()?
            .iter()
            .find(|asset| asset["name"].as_str() == Some(name.as_str()))?;
        let url = asset["browser_download_url"].as_str()?;
        let sha256 = asset["digest"].as_str()?.strip_prefix("sha256:")?;
        let size = asset["size"].as_u64()?;
        let default = format!("{REPO}/releases/download/");
        let hex = sha256.len() == 64
            && sha256
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        (hex && size > 0 && url.starts_with(from.unwrap_or(&default))).then(|| Asset {
            url: url.into(),
            sha256: sha256.into(),
            size,
            name,
        })
    });
    Ok(Release {
        page: format!("{REPO}/releases/tag/v{version}"),
        version,
        file,
    })
}
