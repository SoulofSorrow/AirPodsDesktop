use apd_core::update::{pick_update, Version};

const RELEASES: &str = "https://github.com/SoulofSorrow/AirPodsDesktop/releases";

fn release(tag: &str, prerelease: bool, draft: bool, url: &str) -> String {
    format!(
        r#"{{"tag_name":"{tag}","html_url":"{url}/tag/{tag}","body":"notes {tag}","prerelease":{prerelease},"draft":{draft}}}"#
    )
}

#[test]
fn parses_and_orders_versions() {
    assert_eq!(Version::parse("v0.8.1").unwrap().to_string(), "0.8.1");
    assert_eq!(Version::parse("1.2.3-beta.1").unwrap().pre.as_deref(), Some("beta.1"));
    assert!(Version::parse("1.2").is_none());
    assert!(Version::parse("1.2.3.4").is_none());
    assert!(Version::parse("1.2.3-").is_none());
    assert!(Version::parse("1.2.3").unwrap() > Version::parse("1.2.3-rc.1").unwrap());
    assert!(Version::parse("1.10.0").unwrap() > Version::parse("1.9.9").unwrap());
}

#[test]
fn picks_the_newest_trusted_release() {
    let json = format!(
        "[{},{},{},{},{}]",
        release("v0.9.0", false, true, RELEASES),
        release("v0.8.2", true, false, RELEASES),
        release("v0.8.1", false, false, RELEASES),
        release("v9.9.9", false, false, "https://github.com/Other/AirPodsDesktop/releases"),
        release("v0.7.1", false, false, RELEASES),
    );
    let current = Version::parse("0.8.0").unwrap();

    let update = pick_update(&json, RELEASES, &current, false, "").unwrap().unwrap();
    assert_eq!(update.version.to_string(), "0.8.1");
    assert_eq!(update.url, format!("{RELEASES}/tag/v0.8.1"));
    assert_eq!(update.notes, "notes v0.8.1");

    let update = pick_update(&json, RELEASES, &current, true, "").unwrap().unwrap();
    assert_eq!(update.version.to_string(), "0.8.2");

    assert!(pick_update(&json, RELEASES, &current, false, "0.8.1").unwrap().is_none());
    assert!(pick_update(&json, RELEASES, &Version::parse("0.8.1").unwrap(), false, "").unwrap().is_none());
    assert!(pick_update("{", RELEASES, &current, false, "").is_err());
}
