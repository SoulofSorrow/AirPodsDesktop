//! Picks an update from the GitHub releases of the repository.

use serde::Deserialize;

/// A version `major.minor.patch` with an optional pre-release suffix such as `-beta.1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl Version {
    /// Accepts `1.2.3`, `v1.2.3` and `1.2.3-beta.1`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().strip_prefix('v').unwrap_or(text.trim());
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) if !pre.is_empty() => (core, Some(pre.to_owned())),
            Some(_) => return None,
            None => (text, None),
        };
        let mut parts = core.split('.').map(str::parse::<u64>);
        let version = Self { major: parts.next()?.ok()?, minor: parts.next()?.ok()?, patch: parts.next()?.ok()?, pre };
        parts.next().is_none().then_some(version)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    /// A release sorts after its pre-releases; pre-releases compare as text.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)).then_with(|| {
            match (&self.pre, &other.pre) {
                (None, None) => std::cmp::Ordering::Equal,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (Some(_), None) => std::cmp::Ordering::Less,
                (Some(lhs), Some(rhs)) => lhs.cmp(rhs),
            }
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: Version,
    /// Release page, where the user downloads the installer.
    pub url: String,
    pub notes: String,
    pub prerelease: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("the releases response is not valid JSON: {0}")]
    Parse(#[from] serde_json::Error),
}

/// The newest release that is newer than `current`.
///
/// Releases whose page is not under `releases_url` are ignored, so a response from another
/// repository can never point the user elsewhere. A skipped version is not offered again.
pub fn pick_update(
    releases_json: &str,
    releases_url: &str,
    current: &Version,
    include_prereleases: bool,
    skipped_version: &str,
) -> Result<Option<ReleaseInfo>, UpdateError> {
    let releases: Vec<GitHubRelease> = serde_json::from_str(releases_json)?;
    let expected_prefix = format!("{}/", releases_url.trim_end_matches('/'));

    let best = releases
        .into_iter()
        .filter(|release| !release.draft && (include_prereleases || !release.prerelease))
        .filter(|release| {
            let trusted = release.html_url.starts_with(&expected_prefix);
            if !trusted {
                log::warn!("Ignoring release {} with an unexpected page {}.", release.tag_name, release.html_url);
            }
            trusted
        })
        .filter_map(|release| Version::parse(&release.tag_name).map(|version| (version, release)))
        .filter(|(version, _)| version > current && version.to_string() != skipped_version)
        .max_by(|(lhs, _), (rhs, _)| lhs.cmp(rhs));

    Ok(best.map(|(version, release)| ReleaseInfo {
        version,
        url: release.html_url,
        notes: release.body.unwrap_or_default(),
        prerelease: release.prerelease,
    }))
}
