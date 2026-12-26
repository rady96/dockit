//! Turns what a phone reports into the Overview page. Everything here only reads.

use serde::Serialize;
use std::collections::HashMap;

/// One shell call, so a slow Wi-Fi link pays for a single round trip.
pub const SCRIPT: &str = "for p in ro.product.marketname ro.product.vendor.marketname ro.vendor.oplus.market.name ro.config.marketing_name \
ro.product.manufacturer ro.product.model ro.build.version.release ro.build.version.security_patch ro.soc.manufacturer ro.soc.model \
ro.boot.flash.locked ro.boot.verifiedbootstate; do echo \"$p: $(getprop $p)\"; done; \
dumpsys battery; cat /proc/meminfo; wm size; dumpsys diskstats | grep Size:; echo \"su: $(which su)\"; echo \"df: $(df -k /data | tail -n 1)\"";

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct StoragePart {
    pub name: &'static str,
    pub size: String,
    /// Part of the whole storage, 0 to 1.
    pub share: f64,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Fact {
    pub key: String,
    pub value: String,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Overview {
    pub name: String,
    pub free: String,
    pub total: String,
    pub battery: String,
    pub battery_note: String,
    pub memory: String,
    pub memory_note: String,
    pub parts: Vec<StoragePart>,
    pub facts: Vec<Fact>,
}

/// Lines like `key: value`, without the empty ones.
pub fn values(out: &str) -> HashMap<&str, &str> {
    out.lines()
        .filter_map(|l| l.trim().split_once(':'))
        .map(|(k, v)| (k, v.trim()))
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

/// The name people know, or maker and model when the phone does not say.
pub fn phone_name(values: &HashMap<&str, &str>) -> String {
    let text = |key: &str| values.get(key).copied();
    let maker = text("ro.product.manufacturer").unwrap_or_default();
    let model = text("ro.product.model").unwrap_or("Android phone");
    let known = [
        "ro.product.marketname",
        "ro.product.vendor.marketname",
        "ro.vendor.oplus.market.name",
        "ro.config.marketing_name",
    ];
    known.into_iter().find_map(text).map_or_else(
        || {
            if model.starts_with(maker) {
                model.into()
            } else {
                format!("{maker} {model}")
            }
        },
        String::from,
    )
}

pub fn parse(out: &str) -> Option<Overview> {
    let values = values(out);
    let text = |key: &str| values.get(key).copied();
    let number = |key: &str| text(key)?.split_whitespace().next()?.parse::<f64>().ok();
    let known = |value: Option<String>| value.unwrap_or("Unknown".into());

    // Filesystem, total, used, available, in KiB. Without it there is nothing useful to draw.
    let df: Vec<f64> = text("df")?
        .split_whitespace()
        .skip(1)
        .take(3)
        .filter_map(|n| n.parse::<f64>().ok())
        .map(|k| k * 1024.0)
        .collect();
    let [total, _, free] = df[..] else {
        return None;
    };
    if total <= 0.0 {
        return None;
    }
    let used = total - free;

    // Android counts these about once a day. App data already includes the cache.
    let size = |key: &str| number(key).unwrap_or(0.0);
    let (photos, videos, music) = (size("Photos Size"), size("Videos Size"), size("Audio Size"));
    let apps = size("App Size") + size("App Data Size");
    let other = (used - photos - videos - music - apps).max(0.0);
    let sizes = [
        ("Photos", photos),
        ("Videos", videos),
        ("Apps", apps),
        ("Music", music),
        ("Other", other),
    ];
    let parts = sizes
        .map(|(name, bytes)| StoragePart {
            name,
            size: gb(bytes),
            share: bytes / total,
        })
        .to_vec();

    let model = text("ro.product.model").unwrap_or("Android phone");
    let name = phone_name(&values);

    let state = match number("status").map(|n| n as i32) {
        Some(2) => "Charging",
        Some(3 | 4) => "Not charging",
        Some(5) => "Full",
        _ => "Unknown",
    };
    let health = match number("health").map(|n| n as i32) {
        Some(2) => "Good",
        Some(3) => "Too hot",
        Some(4) => "Worn out",
        Some(5) => "Voltage too high",
        Some(6) => "Failing",
        Some(7) => "Too cold",
        _ => "Unknown",
    };
    let bootloader = match (
        text("ro.boot.flash.locked"),
        text("ro.boot.verifiedbootstate"),
    ) {
        (Some("0"), _) | (_, Some("orange")) => "Unlocked",
        (Some("1"), _) | (_, Some("green")) => "Locked",
        _ => "Unknown",
    };
    let soc_maker = match text("ro.soc.manufacturer") {
        Some("QTI") => "Qualcomm",
        other => other.unwrap_or_default(),
    };
    let fact = |key: &str, value: String| Fact {
        key: key.into(),
        value: value.into(),
    };

    Some(Overview {
        name,
        free: format!("{} free", gb(free)),
        total: format!("of {} for your data", gb(total)),
        battery: known(number("level").map(|n| format!("{n}%"))),
        battery_note: number("temperature")
            .map_or(state.into(), |t| format!("{state}, {:.0} °C", t / 10.0)),
        memory: known(number("MemAvailable").map(|k| gb(k * 1024.0))),
        memory_note: known(number("MemTotal").map(|k| format!("of {}", gb(k * 1024.0)))),
        parts,
        facts: vec![
            fact("Model", model.into()),
            fact(
                "Android",
                known(text("ro.build.version.release").map(Into::into)),
            ),
            fact(
                "Security patch",
                known(text("ro.build.version.security_patch").map(date)),
            ),
            fact(
                "Processor",
                known(text("ro.soc.model").map(|m| format!("{soc_maker} {m}").trim().into())),
            ),
            fact(
                "Screen",
                known(text("Physical size").map(|s| s.replace('x', " × "))),
            ),
            fact("Battery health", health.into()),
            fact("Bootloader", bootloader.into()),
            fact(
                "Root",
                if text("su").is_some() {
                    "Found"
                } else {
                    "Not found"
                }
                .into(),
            ),
        ],
    })
}

pub fn gb(bytes: f64) -> String {
    let n = bytes / 1e9;
    if n >= 100.0 {
        format!("{n:.0} GB")
    } else {
        format!("{n:.1} GB")
    }
}

/// 2026-11-01 becomes 1 Nov 2026. Anything else is shown as it came.
pub fn date(iso: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut parts = iso.split('-').map(|p| p.parse::<usize>().ok());
    match (
        parts.next().flatten(),
        parts.next().flatten(),
        parts.next().flatten(),
    ) {
        (Some(y), Some(m @ 1..=12), Some(d)) => format!("{d} {} {y}", MONTHS[m - 1]),
        _ => iso.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: &str = "ro.product.marketname: \r\nro.vendor.oplus.market.name: Example Phone 7\r\nro.product.manufacturer: Example\r\nro.product.model: EX-7\r\n\
ro.build.version.release: 17\r\nro.build.version.security_patch: 2026-11-01\r\nro.soc.manufacturer: QTI\r\nro.soc.model: SM8650\r\nro.boot.flash.locked: 1\r\n\
Current OPLUS Battery Service state:\r\n  PhoneTemp: 999\r\nCurrent Battery Service state:\r\n  status: 3\r\n  health: 2\r\n  level: 89\r\n  temperature: 310\r\n\
MemTotal:       8000000 kB\r\nMemAvailable:    4000000 kB\r\nPhysical size: 1080x2400\r\n\
App Size: 30000000000\r\nApp Data Size: 40000000000\r\nApp Cache Size: 5000000000\r\nPhotos Size: 10000000000\r\nVideos Size: 20000000000\r\nAudio Size: 2000000000\r\nSystem Size: 512000000000\r\n\
su: \r\ndf: /dev/block/dm-1 500000000 150000000 350000000  30% /data/user/0\r\n";

    #[test]
    fn reads_a_whole_phone() {
        let o = parse(PHONE).unwrap();
        assert_eq!(
            (o.name.as_str(), o.free.as_str(), o.total.as_str()),
            ("Example Phone 7", "358 GB free", "of 512 GB for your data")
        );
        assert_eq!(
            (
                o.battery.as_str(),
                o.battery_note.as_str(),
                o.memory.as_str()
            ),
            ("89%", "Not charging, 31 °C", "4.1 GB")
        );
        assert_eq!(
            o.parts.iter().map(|p| p.size.as_str()).collect::<Vec<_>>(),
            ["10.0 GB", "20.0 GB", "70.0 GB", "2.0 GB", "51.6 GB"]
        );
        let filled: f64 = o.parts.iter().map(|p| p.share).sum();
        assert!((filled - 153.6 / 512.0).abs() < 0.01, "{filled}");
        assert_eq!(o.facts[2].value, "1 Nov 2026");
        assert_eq!(o.facts[7].value, "Not found");
    }

    #[test]
    fn missing_values_say_unknown_and_missing_storage_shows_nothing() {
        let o = parse("ro.product.manufacturer: samsung\nro.product.model: SM-A546B\ndf: /dev/x 1000 400 600 40% /data").unwrap();
        assert_eq!(
            (o.name.as_str(), o.battery.as_str(), o.memory.as_str()),
            ("samsung SM-A546B", "Unknown", "Unknown")
        );
        assert!(parse("").is_none() && parse("df: /dev/x 0 0 0 0% /data").is_none());
    }
}
