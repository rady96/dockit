//! Which preinstalled apps can go, and what is on the phone.
//! Only packages reviewed in CATALOG can be removed. Everything else on the phone stays locked.

use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// Only reads. `-u` also lists system apps that were removed for this user.
// shortcut: handles the main user only, add a user picker if work profiles need it.
pub const LIST: &str = "pm list packages -s --user 0; echo @@; pm list packages -s -u --user 0; echo @@; \
dumpsys diskstats | grep -E '^(Package Names|App Data Sizes):'";

#[derive(Clone, Serialize)]
pub struct AppRow {
    pub name: String,
    pub package: String,
    about: &'static str,
    /// Data of the app in MB.
    size: i32,
    safety: i32,
    pub removed: bool,
}

const SAFE: i32 = 0;
const CHECK: i32 = 1;
const NEEDED: i32 = 2;
const UNREVIEWED: i32 = 3;

/// Package, name, what it does or what stops, safety.
#[rustfmt::skip]
const CATALOG: &[(&str, &str, &str, i32)] = &[
    ("com.facebook.appmanager", "Facebook App Manager", "Updates Facebook apps in the background", SAFE),
    ("com.facebook.services", "Facebook Services", "Preloaded background helper", SAFE),
    ("com.facebook.system", "Facebook App Installer", "Installs Facebook apps in the background", SAFE),
    ("com.taboola.scoop", "Taboola News", "Sponsored news and ads", SAFE),
    ("com.netflix.partner.activation", "Netflix activation", "Preloaded Netflix helper", SAFE),
    ("com.microsoft.skydrive", "OneDrive", "Preloaded cloud storage", SAFE),
    ("com.android.egg", "Android Easter egg", "Hidden game in the Android version screen", SAFE),
    ("com.android.dreams.basic", "Basic screen savers", "Simple screen savers", SAFE),
    ("com.google.android.apps.tachyon", "Google Meet", "Video calls, also on Play Store", SAFE),
    ("com.google.android.apps.nbu.files", "Files by Google", "Second file manager, also on Play Store", SAFE),
    ("com.google.android.youtube", "YouTube", "Videos open in the browser instead", SAFE),
    ("com.google.android.feedback", "Market Feedback Agent", "Sends crash reports to Google", SAFE),
    ("com.google.ar.lens", "Google Lens", "Shortcut icon for Lens", SAFE),
    ("com.google.android.printservice.recommendation", "Print suggestions", "Suggests printer add-ons", SAFE),
    ("com.google.android.gm", "Gmail", "Email app, also on Play Store", CHECK),
    ("com.google.android.calendar", "Google Calendar", "Its reminders stop", CHECK),
    ("com.google.android.apps.photos", "Google Photos", "Cloud photo backup stops", CHECK),
    ("com.google.android.apps.maps", "Google Maps", "Navigation and shared places stop", CHECK),
    ("com.google.android.apps.bard", "Gemini", "The assistant may stop answering", CHECK),
    ("com.google.android.googlequicksearchbox", "Google", "Search, voice and Discover stop", CHECK),
    ("com.google.android.apps.wellbeing", "Digital Wellbeing", "App limits and bedtime mode stop", CHECK),
    ("com.google.android.apps.walletnfcrel", "Google Wallet", "Tap to pay stops", CHECK),
    ("com.google.android.projection.gearhead", "Android Auto", "Stops working in the car", CHECK),
    ("com.google.ar.core", "Google Play Services for AR", "AR apps stop working", CHECK),
    ("com.android.chrome", "Chrome", "Install another browser first", CHECK),
    ("com.android.bips", "Built-in printing", "Printing over Wi-Fi stops", CHECK),
    ("com.android.stk", "SIM toolkit", "The carrier's SIM menu disappears", CHECK),
    ("com.microsoft.appmanager", "Link to Windows", "Phone Link on the PC stops", CHECK),
    // realme, OPPO, OnePlus
    ("com.heytap.browser", "HeyTap Browser", "Browser with news and ads", SAFE),
    ("com.heytap.pictorial", "Lock screen magazine", "Rotating lock screen pictures", SAFE),
    ("com.heytap.music", "HeyTap Music", "Preloaded music player", SAFE),
    ("com.nearme.instant.platform", "Quick apps", "Runs mini apps without installing", SAFE),
    ("com.coloros.childrenspace", "Kids Space", "Restricted mode for children", SAFE),
    ("com.coloros.compass2", "Compass", "Compass app", SAFE),
    ("com.coloros.operationManual", "User manual", "Built-in phone manual", SAFE),
    ("com.oplus.omoji", "Omoji", "Cartoon avatars", SAFE),
    ("com.oplus.statistics.rom", "Usage statistics", "Sends usage data to the maker", SAFE),
    ("com.heytap.market", "App Market", "The maker's own app updates stop", CHECK),
    ("com.heytap.cloud", "HeyTap Cloud", "The maker's cloud sync stops", CHECK),
    ("com.oplus.games", "Games", "Game panel and game modes stop", CHECK),
    ("com.oplus.themestore", "Theme Store", "New themes and fonts stop", CHECK),
    ("com.coloros.assistantscreen", "Shelf", "The Shelf panel stops opening", CHECK),
    ("com.coloros.weather2", "Weather", "Weather app and widget stop", CHECK),
    ("com.coloros.video", "Videos", "Local videos need another player", CHECK),
    ("com.coloros.soundrecorder", "Recorder", "Voice recorder app", CHECK),
    // Samsung
    ("com.samsung.android.app.spage", "Samsung Free", "News and ads by the home screen", SAFE),
    ("com.samsung.android.tvplus", "Samsung TV Plus", "Streaming channels with ads", SAFE),
    ("com.samsung.android.arzone", "AR Zone", "Launcher for AR camera extras", SAFE),
    ("com.samsung.android.app.tips", "Samsung Tips", "Tips and product news", SAFE),
    ("com.samsung.sree", "Samsung Global Goals", "Charity app with ads", SAFE),
    ("com.samsung.android.bixby.agent", "Bixby Voice", "The side key stops opening Bixby", CHECK),
    ("com.samsung.android.visionintelligence", "Bixby Vision", "Camera app loses scanning", CHECK),
    // Xiaomi
    ("com.miui.analytics", "Xiaomi Analytics", "Sends usage data to the maker", SAFE),
    ("com.xiaomi.mipicks", "GetApps", "The maker's own app updates stop", CHECK),
    // Named so people can see why they are locked
    ("android", "Android system", "The phone cannot start without it", NEEDED),
    ("com.android.systemui", "System UI", "Status bar, lock screen and navigation", NEEDED),
    ("com.android.settings", "Settings", "The settings app", NEEDED),
    ("com.android.phone", "Phone services", "Calls and mobile data", NEEDED),
    ("com.android.launcher", "Home screen", "The home screen itself", NEEDED),
    ("com.google.android.gms", "Google Play services", "Most apps need it to work", NEEDED),
    ("com.google.android.gsf", "Google Services Framework", "Google sign-in and notifications", NEEDED),
    ("com.android.vending", "Google Play Store", "Installs and updates your apps", NEEDED),
    ("com.google.android.webview", "Android System WebView", "Shows web pages inside apps", NEEDED),
    ("com.google.android.packageinstaller", "Package installer", "Installs apps", NEEDED),
];

/// The last check before a removal reaches the phone, whatever the window asked for.
pub fn removable(package: &str) -> bool {
    CATALOG
        .iter()
        .any(|&(p, _, _, safety)| p == package && safety < NEEDED)
}

/// Package names go into a shell command, so only plain ones are allowed.
pub fn plain(package: &str) -> bool {
    !package.is_empty()
        && package
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
}

/// None when the phone did not return a usable list.
pub fn parse(out: &str) -> Option<Vec<AppRow>> {
    let mut sections = out.split("@@");
    let mut packages = || -> Option<HashSet<&str>> {
        Some(
            sections
                .next()?
                .lines()
                .filter_map(|l| l.trim().strip_prefix("package:"))
                .collect(),
        )
    };
    let (installed, all) = (packages()?, packages()?);
    if installed.is_empty() {
        return None;
    }
    let sizes = sections.next().map(data_sizes).unwrap_or_default();
    let reviewed: HashMap<_, _> = CATALOG
        .iter()
        .map(|&(package, name, about, safety)| (package, (name, about, safety)))
        .collect();

    let mut apps: Vec<AppRow> = installed
        .union(&all)
        .filter(|p| plain(p))
        .map(|&package| {
            let (name, about, safety) = reviewed.get(package).copied().unwrap_or((
                package,
                "Not reviewed yet, so it stays locked",
                UNREVIEWED,
            ));
            let bytes = sizes.get(package).copied().unwrap_or(0.0);
            AppRow {
                name: name.into(),
                package: package.into(),
                about,
                size: (bytes / 1e6).round() as i32,
                safety,
                removed: !installed.contains(package),
            }
        })
        .collect();
    apps.sort_by_cached_key(|a| (a.safety, a.name.to_lowercase()));
    Some(apps)
}

/// Two lines of equal length: `Package Names: ["a","b"]` and `App Data Sizes: [1,2]`.
fn data_sizes(section: &str) -> HashMap<&str, f64> {
    let list = |key: &str| {
        let line = section
            .lines()
            .find_map(|l| l.trim().strip_prefix(key))
            .unwrap_or_default();
        line.trim()
            .trim_matches(['[', ']'])
            .split(',')
            .map(|v| v.trim().trim_matches('"'))
            .collect::<Vec<_>>()
    };
    list("Package Names:")
        .into_iter()
        .zip(list("App Data Sizes:"))
        .filter_map(|(p, n)| Some((p, n.parse().ok()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: &str = "package:com.android.systemui\r\npackage:com.facebook.services\r\npackage:com.android.chrome\r\npackage:com.vendor.Radio\r\n@@\r\n\
package:com.android.systemui\r\npackage:com.facebook.services\r\npackage:com.android.chrome\r\npackage:com.vendor.Radio\r\npackage:com.android.egg\r\n@@\r\n\
Package Names: [\"com.android.chrome\",\"com.facebook.services\"]\r\nApp Data Sizes: [412000000,1600000]\r\n";

    #[test]
    fn only_reviewed_apps_can_be_removed() {
        assert!(removable("com.facebook.services"));
        for package in [
            "com.android.systemui",
            "com.vendor.Radio",
            "com.google.android.gms",
            "",
            "com.facebook.services; reboot",
        ] {
            assert!(!removable(package), "{package}");
        }
        assert!(plain("com.vendor.Radio_2") && !plain("a;b") && !plain("a b") && !plain("$(x)"));
    }

    #[test]
    fn list_shows_sizes_and_removed_apps() {
        let apps = parse(PHONE).unwrap();
        let row = |p: &str| apps.iter().find(|a| a.package == p).unwrap();
        assert_eq!(
            (
                row("com.android.chrome").size,
                row("com.facebook.services").size,
                row("com.vendor.Radio").size
            ),
            (412, 2, 0)
        );
        assert!(row("com.android.egg").removed && !row("com.android.chrome").removed);
        assert_eq!(
            (row("com.vendor.Radio").safety, apps.len()),
            (UNREVIEWED, 5)
        );
        assert!(parse("").is_none() && parse("error: device offline").is_none());
    }

    #[test]
    fn catalog_has_no_duplicates() {
        assert_eq!(
            CATALOG.iter().map(|c| c.0).collect::<HashSet<_>>().len(),
            CATALOG.len()
        );
    }
}
