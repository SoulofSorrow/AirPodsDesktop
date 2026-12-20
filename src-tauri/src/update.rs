//! Looks for a newer release on GitHub. The user downloads it from the release page.

use std::time::Duration;

use apd_core::settings::Settings;
use apd_core::update::{pick_update, Version};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{AppState, UpdateInfo};
use crate::tray;

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const FIRST_CHECK: Duration = Duration::from_secs(10);
const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("cannot reach GitHub: {0}")]
    Http(#[from] ureq::Error),
    #[error(transparent)]
    Parse(#[from] apd_core::update::UpdateError),
}

fn api_url() -> String {
    let path = REPOSITORY.trim_start_matches("https://github.com/");
    format!("https://api.github.com/repos/{path}/releases?per_page=30")
}

/// Asks GitHub for the releases. Blocks for up to 20 seconds.
pub fn check(settings: &Settings) -> Result<Option<UpdateInfo>, UpdateError> {
    // Schannel and the Windows certificate store, like every other app on the machine.
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build();
    let agent: ureq::Agent =
        ureq::Agent::config_builder().tls_config(tls).timeout_global(Some(Duration::from_secs(20))).build().into();
    let body = agent
        .get(&api_url())
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", concat!("AirPodsDesktop/", env!("CARGO_PKG_VERSION")))
        .call()?
        .body_mut()
        .read_to_string()?;
    let current = Version::parse(env!("CARGO_PKG_VERSION")).expect("the package version is valid");
    let releases_url = format!("{REPOSITORY}/releases");
    let release = pick_update(&body, &releases_url, &current, settings.include_prereleases, &settings.skipped_version)?;
    Ok(release.map(|release| UpdateInfo {
        version: release.version.to_string(),
        url: release.url,
        notes: release.notes,
        prerelease: release.prerelease,
    }))
}

/// Stores and announces the result of a check.
pub fn apply(app: &AppHandle, update: Option<UpdateInfo>) {
    let state = app.state::<AppState>();
    if state.update() == update {
        return;
    }
    if let Some(update) = &update {
        log::info!("Version {} is available at {}", update.version, update.url);
    }
    state.set_update(update.clone());
    if let Err(error) = app.emit("update", update) {
        log::warn!("Announcing the update failed: {error}");
    }
    tray::rebuild_menu(app);
}

/// Checks shortly after the start and then once a day.
pub fn schedule(app: AppHandle) {
    let spawned = std::thread::Builder::new().name("update".into()).spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            match check(&app.state::<AppState>().settings()) {
                Ok(update) => apply(&app, update),
                Err(error) => log::warn!("Update check failed: {error}"),
            }
            std::thread::sleep(INTERVAL);
        }
    });
    if let Err(error) = spawned {
        log::error!("Starting the update check failed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_api_url_from_the_repository() {
        assert_eq!(api_url(), "https://api.github.com/repos/SoulofSorrow/AirPodsDesktop/releases?per_page=30");
    }
}
