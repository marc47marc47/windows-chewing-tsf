use std::time::{Duration, SystemTime, UNIX_EPOCH};

use scoped_error::ErrorExt;

pub(crate) mod config;
mod releases;
mod version;

/// Do not ask the release server more often than this, whatever the outcome of the last
/// check was. The check runs inside every application that hosts the input method, so an
/// unthrottled check means a TLS connection per application start.
const CHECK_INTERVAL_SECS: u64 = 3600;

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .as_ref()
        .map(Duration::as_secs)
        .unwrap_or_default()
}

fn checked_recently(last_update_check_time: u64) -> bool {
    unix_now().abs_diff(last_update_check_time) < CHECK_INTERVAL_SECS
}

/// Cheap test (one registry value) whether [`check_for_update`] would do anything, so that
/// callers do not have to start a thread just to find out that it would not.
pub fn update_check_due() -> bool {
    match config::get_last_update_check_time() {
        Some(last) => !checked_recently(last),
        None => true,
    }
}

/// Stores `url` as the known update, touching the registry only when it differs: every
/// write makes all running input method instances reload their configuration.
fn set_update_info_url_if_changed(current: &str, url: &str) {
    if current != url
        && let Err(error) = config::set_update_info_url(url)
    {
        log::error!("{}", error.report());
    }
}

pub fn check_for_update() {
    log::info!("Checking for update...");
    let cfg = match config::get_check_update_config() {
        Ok(cfg) => cfg,
        Err(error) => {
            log::error!("{}", error.report());
            return;
        }
    };

    if !cfg.enabled {
        log::info!("Check for update was disabled; abort");
        set_update_info_url_if_changed(&cfg.current_update_info_url, "");
        return;
    }
    if checked_recently(cfg.last_update_check_time) {
        log::info!("Already checked updates in last one hour; abort");
        return;
    }
    // Claim this check before going to the network: other applications starting at the same
    // moment then see a fresh timestamp and do not all ask the server as well. A failed check
    // is therefore retried after the interval, not on every start.
    if let Err(error) = config::set_last_update_check_time() {
        log::error!("{}", error.report());
    }

    let dll_version = version::chewing_product_version();
    log::info!("Current version = {dll_version}");
    match releases::fetch_releases() {
        Ok(releases) => {
            let newer = releases.into_iter().find(|rel| {
                rel.channel == cfg.channel && version::version_gt(&rel.version, &dll_version)
            });
            match newer {
                Some(rel) => {
                    log::info!("Updates available: version {}", rel.version);
                    set_update_info_url_if_changed(&cfg.current_update_info_url, &rel.url);
                }
                None => {
                    log::info!("No new releases found");
                    set_update_info_url_if_changed(&cfg.current_update_info_url, "");
                }
            }
        }
        Err(error) => {
            // keep what is known: a network failure says nothing about new releases
            log::error!("{}", error.report());
        }
    }
}
