//! Turns raw app facts into advice: where an app came from and whether it can
//! be installed again, which apps look unused, and what to know before
//! removing one.

use crate::apps::AppUsage;

const DAY: u64 = 24 * 60 * 60;
/// Apps not opened for this long count as unused.
pub const UNUSED_AFTER: u64 = 90 * DAY;
/// Apps installed more recently than this aren't called "从未打开" yet.
const GRACE: u64 = 14 * DAY;
/// Smaller caches aren't worth clearing by hand.
const CACHE_WORTH_LISTING: u64 = 10 * 1024 * 1024;
/// Apps that grew this much in a month are growing fast.
pub const GROWING: u64 = 100 * 1024 * 1024;

/// Where an app was installed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Play,
    /// Another app store, by name.
    Store(&'static str),
    /// Installed by opening a downloaded APK file.
    Downloaded,
    /// Came with the phone.
    Preinstalled,
    /// No installer recorded, usually installed from a computer with adb.
    Unknown,
}

/// Installers that can download the app again.
const STORES: &[(&str, &str)] = &[
    ("com.aurora.store", "Aurora Store"),
    ("com.sec.android.app.samsungapps", "Galaxy Store"),
    ("com.amazon.venezia", "Amazon Appstore"),
    ("org.fdroid.fdroid", "F-Droid"),
    ("org.fdroid.basic", "F-Droid"),
    ("com.looker.droidify", "Droid-ify"),
    ("com.machiav3lli.fdroid", "Neo Store"),
    ("dev.imranr.obtainium", "Obtainium"),
    ("com.huawei.appmarket", "AppGallery"),
    ("com.xiaomi.mipicks", "GetApps"),
    ("com.heytap.market", "应用商店"),
];

impl Source {
    pub fn of(app: &AppUsage) -> Source {
        if app.system {
            return Source::Preinstalled;
        }
        match app.installer.as_deref() {
            // The Play Store, or Google's setup and restore tools, which
            // install from it.
            Some(
                "com.android.vending"
                | "com.google.android.feedback"
                | "com.google.android.gms"
                | "com.google.android.apps.restore",
            ) => Source::Play,
            None | Some("com.android.shell") => Source::Unknown,
            Some(installer) => STORES
                .iter()
                .find(|(package, _)| *package == installer)
                .map_or(Source::Downloaded, |(_, name)| Source::Store(name)),
        }
    }

    /// Whether the app can be downloaded again after uninstalling it.
    pub fn reinstallable(self) -> bool {
        matches!(self, Source::Play | Source::Store(_))
    }

    /// Short form for tags: "Play Store", "下载的文件".
    pub fn tag(self) -> &'static str {
        match self {
            Source::Play => "Play Store",
            Source::Store(name) => name,
            Source::Downloaded => "下载的文件",
            Source::Preinstalled => "预装",
            Source::Unknown => "未知来源",
        }
    }
}

/// Whether FreeSize may suggest removing the app. System apps, apps without
/// an icon (keyboards, services, plugins), apps working in the background
/// for the user (default apps, accessibility, device admin) and archived
/// apps are left out of the suggestions.
pub fn suggestable(app: &AppUsage) -> bool {
    !app.system && app.has_launcher && app.protected.is_none() && !app.archived
}

/// The groups the home screen can show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    All,
    Unused,
    NeverOpened,
    NotFromStore,
    /// Apps by the files they saved to shared storage.
    Media,
    /// Apps by cache size.
    Cache,
    /// Apps by how much they grew over the last month.
    Growing,
    Removed,
}

impl View {
    pub const ALL: [View; 8] = [
        View::All,
        View::Unused,
        View::NeverOpened,
        View::NotFromStore,
        View::Media,
        View::Cache,
        View::Growing,
        View::Removed,
    ];

    pub fn id(self) -> &'static str {
        match self {
            View::All => "all",
            View::Unused => "unused",
            View::NeverOpened => "never-opened",
            View::NotFromStore => "not-from-store",
            View::Media => "media",
            View::Cache => "cache",
            View::Growing => "growing",
            View::Removed => "removed",
        }
    }

    pub fn from_id(id: &str) -> Option<View> {
        View::ALL.into_iter().find(|view| view.id() == id)
    }

    pub fn title(self) -> &'static str {
        match self {
            View::All => "全部应用",
            View::Unused => "3 个月未打开",
            View::NeverOpened => "从未打开",
            View::NotFromStore => "非应用商店安装",
            View::Media => "应用保存的文件",
            View::Cache => "最大的缓存",
            View::Growing => "增长迅速",
            View::Removed => "已移除的应用",
        }
    }

    /// Whether `app` belongs in this group. `usage_known` says whether
    /// Android reported any usage history at all; without it nothing can be
    /// called unused.
    pub fn contains(self, app: &AppUsage, usage_known: bool, now: u64) -> bool {
        match self {
            View::All => true,
            View::Unused => {
                usage_known
                    && suggestable(app)
                    && app
                        .last_opened
                        .is_some_and(|t| now.saturating_sub(t) >= UNUSED_AFTER)
            }
            View::NeverOpened => {
                usage_known
                    && suggestable(app)
                    && app.last_opened.is_none()
                    && app
                        .installed_at
                        .is_none_or(|t| now.saturating_sub(t) >= GRACE)
            }
            View::NotFromStore => !app.own && !Source::of(app).reinstallable() && !app.system,
            View::Cache => app.cache_bytes >= CACHE_WORTH_LISTING,
            View::Growing => growing(app),
            // Listed from the report's media and history, not per app.
            View::Media | View::Removed => false,
        }
    }
}

/// Grew by [`GROWING`] or more over the last month.
pub fn growing(app: &AppUsage) -> bool {
    app.growth.is_some_and(|g| g.bytes >= GROWING as i64)
}

/// What to know about a few well-known apps before clearing or removing them.
pub fn tip(package: &str) -> Option<&'static str> {
    Some(match package {
        "org.thoughtcrime.securesms" => {
            "Signal keeps your messages only on this phone. Clearing its storage or \
             uninstalling it deletes them, unless you've set up a backup in Signal's settings."
        }
        "com.whatsapp" | "com.whatsapp.w4b" => {
            "Chats come back after a reinstall only from a Google Drive backup. To free space \
             safely, use WhatsApp's Settings → Storage and data → Manage storage, which lists \
             the biggest chats and files."
        }
        "org.telegram.messenger" | "org.telegram.messenger.web" => {
            "Telegram keeps chats online, so most of its space is cached media. Settings → Data \
             and storage → Storage usage clears it."
        }
        "com.google.android.aicore" => {
            "Android's on-device AI model (Gemini Nano). Clearing it only makes Android download \
             it again."
        }
        "com.spotify.music"
        | "com.google.android.apps.youtube.music"
        | "com.google.android.youtube"
        | "com.netflix.mediaclient"
        | "com.amazon.avod.thirdpartyclient"
        | "com.disney.disneyplus" => {
            "Most of this is probably offline downloads. Remove the ones you don't need inside \
             the app."
        }
        "com.google.android.apps.photos" => {
            "“Free up space” in the Photos app (under your profile picture) removes copies that \
             are already backed up."
        }
        "com.google.android.apps.maps" => {
            "离线地图可能占用数 GB:地图 → 你的头像 → 离线地图。"
        }
        _ => return None,
    })
}

/// The developer-declared category, if any.
pub fn category(id: i32) -> Option<&'static str> {
    Some(match id {
        0 => "游戏",
        1 => "音频",
        2 => "视频",
        3 => "照片与图片",
        4 => "社交",
        5 => "新闻",
        6 => "地图",
        7 => "效率办公",
        8 => "无障碍",
        _ => return None,
    })
}

/// "今天", "3 days ago", "5 months ago".
pub fn ago(now: u64, then: u64) -> String {
    let days = now.saturating_sub(then) / DAY;
    match days {
        0 => "今天".into(),
        1 => "昨天".into(),
        2..=13 => format!("{days} 天前"),
        14..=59 => format!("{} 周前", days / 7),
        60..=729 => format!("{} 个月前", days / 30),
        _ => format!("{} 年前", days / 365),
    }
}

/// "2026年3月12日" (UTC).
pub fn date(secs: u64) -> String {
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = (secs / DAY) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const MONTHS: [&str; 12] = [
        "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月",
    ];
    format!("{year}年{}{day}日", MONTHS[(month - 1) as usize])
}

/// "2 h 10 min", "35 min".
pub fn duration(secs: u64) -> String {
    let minutes = secs / 60;
    match minutes {
        0 => "不到一分钟".into(),
        1..=59 => format!("{minutes} 分钟"),
        _ if minutes.is_multiple_of(60) => format!("{} 小时", minutes / 60),
        _ => format!("{} 小时 {} 分钟", minutes / 60, minutes % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_790_000_000; // Sep 2026

    fn app() -> AppUsage {
        AppUsage {
            package: "p".into(),
            label: "应用".into(),
            installer: Some("com.android.vending".into()),
            has_launcher: true,
            installed_at: Some(NOW - 400 * DAY),
            last_opened: Some(NOW - DAY),
            ..AppUsage::default()
        }
    }

    #[test]
    fn sources() {
        let mut a = app();
        assert_eq!(Source::of(&a), Source::Play);
        a.installer = Some("com.google.android.apps.restore".into());
        assert_eq!(Source::of(&a), Source::Play);
        a.installer = Some("org.fdroid.fdroid".into());
        assert_eq!(Source::of(&a), Source::Store("F-Droid"));
        a.installer = Some("com.google.android.packageinstaller".into());
        assert_eq!(Source::of(&a), Source::Downloaded);
        a.installer = None;
        assert_eq!(Source::of(&a), Source::Unknown);
        a.system = true;
        assert_eq!(Source::of(&a), Source::Preinstalled);
        assert!(Source::Store("F-Droid").reinstallable());
        assert!(!Source::Downloaded.reinstallable());
    }

    #[test]
    fn unused_needs_old_last_use_and_usage_history() {
        let mut a = app();
        assert!(!View::Unused.contains(&a, true, NOW));
        a.last_opened = Some(NOW - 120 * DAY);
        assert!(View::Unused.contains(&a, true, NOW));
        assert!(!View::Unused.contains(&a, false, NOW));
        assert!(!View::NeverOpened.contains(&a, true, NOW));
    }

    #[test]
    fn never_opened_skips_new_installs() {
        let mut a = app();
        a.last_opened = None;
        assert!(View::NeverOpened.contains(&a, true, NOW));
        a.installed_at = Some(NOW - 3 * DAY);
        assert!(!View::NeverOpened.contains(&a, true, NOW));
    }

    #[test]
    fn suggestions_leave_out_apps_working_in_the_background() {
        let mut a = app();
        a.last_opened = Some(NOW - 300 * DAY);
        for change in [
            |a: &mut AppUsage| a.system = true,
            |a: &mut AppUsage| a.has_launcher = false,
            |a: &mut AppUsage| a.protected = Some("键盘".into()),
            |a: &mut AppUsage| a.archived = true,
        ] {
            let mut b = a.clone();
            change(&mut b);
            assert!(!View::Unused.contains(&b, true, NOW));
        }
    }

    #[test]
    fn not_from_store_skips_store_and_system_apps_and_itself() {
        let mut a = app();
        assert!(!View::NotFromStore.contains(&a, true, NOW));
        a.installer = Some("com.android.chrome".into());
        assert!(View::NotFromStore.contains(&a, true, NOW));
        a.own = true;
        assert!(!View::NotFromStore.contains(&a, true, NOW));
    }

    #[test]
    fn view_ids_round_trip() {
        for view in View::ALL {
            assert_eq!(View::from_id(view.id()), Some(view));
        }
    }

    #[test]
    fn formatting() {
        assert_eq!(ago(NOW, NOW - 3600), "今天");
        assert_eq!(ago(NOW, NOW - 5 * DAY), "5 天前");
        assert_eq!(ago(NOW, NOW - 20 * DAY), "2 weeks ago");
        assert_eq!(ago(NOW, NOW - 100 * DAY), "3 个月前");
        assert_eq!(ago(NOW, NOW - 800 * DAY), "2 years ago");
        assert_eq!(date(0), "1970年1月1日");
        assert_eq!(date(1_772_323_200), "1 Mar 2026");
        assert_eq!(date(951_782_400), "2000年2月29日");
        assert_eq!(duration(30), "不到一分钟");
        assert_eq!(duration(35 * 60), "35 min");
        assert_eq!(duration(2 * 3600), "2 h");
        assert_eq!(duration(2 * 3600 + 600), "2 h 10 min");
    }
}
