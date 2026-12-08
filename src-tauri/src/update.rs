// Check the public GitHub release feed for a newer app version.
// This only reports an update and links to the release; installation is
// handled by the installer the user downloads.
use serde::Serialize;
use std::time::Duration;

const LATEST_RELEASE: &str =
    "https://api.github.com/repos/Apechi/XiaomayEarbudsWin/releases/latest";
const RELEASE_URL_PREFIX: &str = "https://github.com/Apechi/XiaomayEarbudsWin/releases/";

#[derive(Debug, Serialize)]
pub struct UpdateInfo {
    pub current: String,
    pub version: String,
    pub url: String,
}

#[derive(Debug, serde::Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

fn release_version(tag: &str) -> Option<semver::Version> {
    let trimmed = tag
        .strip_prefix('v')
        .or_else(|| tag.strip_prefix('V'))
        .unwrap_or(tag);
    semver::Version::parse(trimmed).ok()
}

pub async fn check() -> Result<Option<UpdateInfo>, String> {
    let current_text = env!("CARGO_PKG_VERSION");
    let current =
        semver::Version::parse(current_text).map_err(|e| format!("bad app version: {e}"))?;

    let client = reqwest::Client::builder()
        .user_agent(concat!("XiaomayEarbudsWin/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("update check: {e}"))?;

    let response = client
        .get(LATEST_RELEASE)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("update check failed: {e}"))?;

    // The repository is public; a missing release is not an error.
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("GitHub returned {}", response.status()));
    }

    let release: Release = response
        .json()
        .await
        .map_err(|e| format!("invalid release data: {e}"))?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    if !release.html_url.starts_with(RELEASE_URL_PREFIX) {
        return Err("unexpected release URL".into());
    }
    let Some(latest) = release_version(&release.tag_name) else {
        return Ok(None);
    };

    if latest > current {
        Ok(Some(UpdateInfo {
            current: current.to_string(),
            version: latest.to_string(),
            url: release.html_url,
        }))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::release_version;

    #[test]
    fn parses_release_tags() {
        assert_eq!(release_version("v0.0.4").unwrap().to_string(), "0.0.4");
        assert_eq!(release_version("V1.2.3").unwrap().to_string(), "1.2.3");
        assert_eq!(release_version("0.1.0").unwrap().to_string(), "0.1.0");
        assert!(release_version("nightly").is_none());
        assert!(release_version("v0.0.4").unwrap() > semver::Version::parse("0.0.3").unwrap());
    }
}
