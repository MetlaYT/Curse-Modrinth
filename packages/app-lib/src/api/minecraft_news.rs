//! Minecraft news and critical issue feed shown in the launcher sidebar.
//!
//! News come from the official launcher content feeds published by Mojang,
//! critical issues from the Mojang bug tracker and the NVD. Everything is
//! cached on disk so the feed keeps working offline.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::time::Duration;

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::State;
use crate::util::fetch::INSECURE_REQWEST_CLIENT;
use crate::util::io;

const CACHE_FILE: &str = "minecraft-news-v1.json";
const LAUNCHER_CONTENT: &str = "https://launchercontent.mojang.com";
const MOJIRA_SEARCH: &str = "https://bugs.mojang.com/api/jql-search-post";
const NVD_SEARCH: &str = "https://services.nvd.nist.gov/rest/json/cves/2.0?keywordSearch=Minecraft&resultsPerPage=2000";
const BEDROCK_CHANGELOGS: &str = "https://feedback.minecraft.net/hc/en-us/sections/360001186971-Release-Changelogs";
const ARTICLES: &str = "https://www.minecraft.net/en-us/articles";
const MOJIRA_SEARCH_TERMS: &[&str] =
    &["crash", "launch", "startup", "corrupt", "rendering"];

const REFRESH_INTERVAL: chrono::Duration = chrono::Duration::minutes(30);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const NEWS_HISTORY_LIMIT: usize = 60;
const JAVA_RELEASES_LIMIT: usize = 3;
const JAVA_DEVELOPMENT_VERSIONS_LIMIT: usize = 3;
const BEDROCK_PATCH_NOTES_LIMIT: usize = 3;
const ISSUES_LIMIT: usize = 8;
const RECENT_VERSIONS_WINDOW: chrono::Duration = chrono::Duration::days(150);
const VULNERABILITY_WINDOW: chrono::Duration = chrono::Duration::days(365);
const SUMMARY_LENGTH: usize = 260;

static REFRESH_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct MinecraftNewsFeed {
    pub news: Vec<MinecraftNewsItem>,
    pub issues: Vec<CriticalIssue>,
    pub fetched_at: Option<DateTime<Utc>>,
    /// The last refresh could not reach any source, the feed is from cache.
    #[serde(default)]
    pub offline: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NewsKind {
    Release,
    Snapshot,
    PreRelease,
    ReleaseCandidate,
    Bedrock,
    Announcement,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MinecraftNewsItem {
    pub id: String,
    pub kind: NewsKind,
    pub title: String,
    pub summary: String,
    pub date: DateTime<Utc>,
    pub url: String,
    pub image: Option<String>,
    pub first_seen: DateTime<Utc>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IssueSeverity {
    Critical,
    High,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IssueSource {
    BugTracker,
    Vulnerability,
}

/// A fix confirmed by the official source.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IssueFix {
    /// Mojang set the versions that contain the fix.
    FixedIn { versions: Vec<String> },
    /// NVD lists the first versions that are not affected.
    UpdateTo { versions: Vec<String> },
    /// The vendor published an advisory with the fix, linked by `url`.
    VendorAdvisory,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CriticalIssue {
    pub id: String,
    pub source: IssueSource,
    pub title: String,
    pub summary: String,
    pub severity: IssueSeverity,
    /// Official status of the report, such as `Confirmed` or `Analyzed`.
    pub status: Option<String>,
    pub affected_versions: Vec<String>,
    /// Confirmed cause, `None` when it is not known.
    pub cause: Option<String>,
    /// Confirmed fix, `None` when no fix is confirmed.
    pub fix: Option<IssueFix>,
    pub url: String,
    pub date: DateTime<Utc>,
    pub updated: DateTime<Utc>,
    pub first_seen: DateTime<Utc>,
}

/// Returns the feed. With `refresh`, sources are checked again when the cache
/// is older than the refresh interval; without it only the cache is read, so
/// the call never waits for the network.
#[tracing::instrument]
pub async fn get(refresh: bool) -> crate::Result<MinecraftNewsFeed> {
    let state = State::get().await?;
    let path = state.directories.caches_dir().join(CACHE_FILE);

    let _guard = REFRESH_LOCK.lock().await;
    let cached = match io::read(&path).await {
        Ok(bytes) => serde_json::from_slice::<MinecraftNewsFeed>(&bytes)
            .unwrap_or_default(),
        Err(_) => MinecraftNewsFeed::default(),
    };

    let now = Utc::now();
    let fresh = cached
        .fetched_at
        .is_some_and(|fetched_at| now - fetched_at < REFRESH_INTERVAL);
    if !refresh || fresh {
        return Ok(without_outdated(cached, now));
    }

    let feed = without_outdated(refresh_feed(cached, now).await, now);

    if let Some(parent) = path.parent() {
        io::create_dir_all(parent).await?;
    }
    io::write(&path, serde_json::to_vec(&feed)?).await?;

    Ok(feed)
}

async fn refresh_feed(
    cached: MinecraftNewsFeed,
    now: DateTime<Utc>,
) -> MinecraftNewsFeed {
    let (java, bedrock, articles, bug_tracker, vulnerabilities) = tokio::join!(
        fetch_java_patch_notes(),
        fetch_bedrock_patch_notes(),
        fetch_articles(),
        fetch_bug_tracker_issues(),
        fetch_vulnerabilities(),
    );

    let recent_versions = java.as_ref().ok().map(|(_, versions)| versions);
    let bug_tracker = bug_tracker.map(|issues| {
        issues
            .into_iter()
            .filter(|issue| {
                affects_current_versions(issue, recent_versions, now)
            })
            .collect::<Vec<_>>()
    });
    let replaced_prefixes: Vec<&str> = [
        java.is_ok().then_some("java-"),
        bedrock.is_ok().then_some("bedrock-"),
    ]
    .into_iter()
    .flatten()
    .collect();

    let reached_any = java.is_ok()
        || bedrock.is_ok()
        || articles.is_ok()
        || bug_tracker.is_ok()
        || vulnerabilities.is_ok();

    for (name, error) in [
        ("Java patch notes", java.as_ref().err()),
        ("Bedrock patch notes", bedrock.as_ref().err()),
        ("Minecraft articles", articles.as_ref().err()),
        ("Mojang bug tracker", bug_tracker.as_ref().err()),
        ("NVD", vulnerabilities.as_ref().err()),
    ] {
        if let Some(error) = error {
            tracing::warn!(
                "Failed to fetch Minecraft news from {name}: {error}"
            );
        }
    }

    let first_seen: HashMap<String, DateTime<Utc>> = cached
        .news
        .iter()
        .map(|item| (item.id.clone(), item.first_seen))
        .chain(
            cached
                .issues
                .iter()
                .map(|issue| (issue.id.clone(), issue.first_seen)),
        )
        .collect();
    let seen = |id: &str| first_seen.get(id).copied().unwrap_or(now);

    let mut news: Vec<MinecraftNewsItem> =
        [java.map(|(items, _)| items), bedrock, articles]
            .into_iter()
            .flat_map(|result| result.unwrap_or_default())
            .map(|mut item| {
                item.first_seen = seen(&item.id);
                item
            })
            .collect();

    let fetched_ids: HashSet<String> =
        news.iter().map(|item| item.id.clone()).collect();
    news.extend(
        cached
            .news
            .into_iter()
            .filter(|item| !fetched_ids.contains(&item.id))
            .filter(|item| {
                !replaced_prefixes
                    .iter()
                    .any(|prefix| item.id.starts_with(prefix))
            }),
    );
    news = deduplicate_news(news);
    news.sort_by(|a, b| b.date.cmp(&a.date));
    news.truncate(NEWS_HISTORY_LIMIT);

    let mut issues = Vec::new();
    for (source, fetched) in [
        (IssueSource::BugTracker, bug_tracker),
        (IssueSource::Vulnerability, vulnerabilities),
    ] {
        match fetched {
            Ok(fetched) => {
                issues.extend(fetched.into_iter().map(|mut issue| {
                    issue.first_seen = seen(&issue.id);
                    issue
                }))
            }
            Err(_) => issues.extend(
                cached
                    .issues
                    .iter()
                    .filter(|issue| issue.source == source)
                    .cloned(),
            ),
        }
    }
    sort_issues(&mut issues);
    issues.truncate(ISSUES_LIMIT);

    MinecraftNewsFeed {
        news,
        issues,
        fetched_at: if reached_any {
            Some(now)
        } else {
            cached.fetched_at
        },
        offline: !reached_any,
    }
}

fn without_outdated(
    mut feed: MinecraftNewsFeed,
    now: DateTime<Utc>,
) -> MinecraftNewsFeed {
    feed.issues.retain(|issue| {
        issue.source != IssueSource::Vulnerability
            || now - issue.date < VULNERABILITY_WINDOW
    });
    feed
}

fn deduplicate_news(news: Vec<MinecraftNewsItem>) -> Vec<MinecraftNewsItem> {
    let mut ids = HashSet::new();
    let mut urls = HashSet::new();
    news.into_iter()
        .filter(|item| {
            let url = item
                .url
                .split(['?', '#'])
                .next()
                .unwrap_or_default()
                .trim_end_matches(['/', '.'])
                .trim_end_matches(".html")
                .replace("minecraft.net/en-us/", "minecraft.net/")
                .to_lowercase();
            let shared_url = url == BEDROCK_CHANGELOGS.to_lowercase()
                || url == ARTICLES.to_lowercase();
            ids.insert(item.id.clone()) && (shared_url || urls.insert(url))
        })
        .collect()
}

fn sort_issues(issues: &mut [CriticalIssue]) {
    issues.sort_by(|a, b| {
        let rank = |issue: &CriticalIssue| match issue.severity {
            IssueSeverity::Critical => 0,
            IssueSeverity::High => 1,
        };
        rank(a).cmp(&rank(b)).then(b.updated.cmp(&a.updated))
    });
}

async fn get_json<T: DeserializeOwned>(url: &str) -> crate::Result<T> {
    let response = INSECURE_REQWEST_CLIENT
        .get(url)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await?
        .error_for_status()?;
    Ok(response.json().await?)
}

async fn post_json<T: DeserializeOwned>(
    url: &str,
    body: &Value,
) -> crate::Result<T> {
    let response = INSECURE_REQWEST_CLIENT
        .post(url)
        .timeout(REQUEST_TIMEOUT)
        .header("Accept", "application/json")
        .json(body)
        .send()
        .await?
        .error_for_status()?;
    Ok(response.json().await?)
}

#[derive(Deserialize)]
struct RawEntries {
    entries: Vec<Value>,
}

/// Reads a launcher content feed, skipping entries in an unexpected shape
/// instead of failing the whole feed.
async fn get_entries<T: DeserializeOwned>(url: &str) -> crate::Result<Vec<T>> {
    let feed: RawEntries = get_json(url).await?;
    Ok(feed
        .entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value(entry).ok())
        .collect())
}

#[derive(Deserialize)]
struct LauncherImage {
    url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PatchNote {
    id: String,
    title: String,
    version: String,
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(default)]
    patch_note_type: Option<String>,
    date: String,
    #[serde(default)]
    short_text: String,
    image: Option<LauncherImage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LauncherArticle {
    id: String,
    title: String,
    #[serde(default)]
    text: String,
    category: String,
    date: String,
    read_more_link: String,
    #[serde(default)]
    news_type: Vec<String>,
    news_page_image: Option<LauncherImage>,
    play_page_image: Option<LauncherImage>,
}

#[derive(Default)]
struct RecentVersions {
    /// Every version published recently, snapshots included.
    all: HashSet<String>,
    /// Only the full releases published recently.
    releases: HashSet<String>,
}

/// Returns the latest Java releases with the development versions of the next
/// release, and the versions published recently.
async fn fetch_java_patch_notes()
-> crate::Result<(Vec<MinecraftNewsItem>, RecentVersions)> {
    let notes: Vec<PatchNote> =
        get_entries(&format!("{LAUNCHER_CONTENT}/v2/javaPatchNotes.json"))
            .await?;
    let now = Utc::now();

    let mut notes: Vec<(PatchNote, DateTime<Utc>)> = notes
        .into_iter()
        .filter_map(|note| {
            let date = parse_date(&note.date)?;
            Some((note, date))
        })
        .collect();
    notes.sort_by(|a, b| b.1.cmp(&a.1));

    let is_release = |note: &PatchNote| note.kind.as_deref() == Some("release");
    let mut recent_versions = RecentVersions::default();
    for (note, date) in &notes {
        if now - *date < RECENT_VERSIONS_WINDOW {
            let version = normalize_version(&note.version);
            if is_release(note) {
                recent_versions.releases.insert(version.clone());
            }
            recent_versions.all.insert(version);
        }
    }

    let latest_release = notes
        .iter()
        .find(|(note, _)| is_release(note))
        .map(|(_, date)| *date);
    let mut releases = 0;
    let mut development_versions = 0;
    let items = notes
        .into_iter()
        .filter(|(note, date)| {
            if is_release(note) {
                releases += 1;
                releases <= JAVA_RELEASES_LIMIT
            } else {
                development_versions += 1;
                development_versions <= JAVA_DEVELOPMENT_VERSIONS_LIMIT
                    && latest_release.is_none_or(|release| *date > release)
            }
        })
        .map(|(note, date)| {
            let kind = if note.kind.as_deref() == Some("release") {
                NewsKind::Release
            } else if note.version.contains("-rc-") {
                NewsKind::ReleaseCandidate
            } else if note.version.contains("-pre-") {
                NewsKind::PreRelease
            } else {
                NewsKind::Snapshot
            };
            MinecraftNewsItem {
                id: format!("java-{}", note.id),
                kind,
                url: java_article_url(&note.version, kind),
                title: note.title,
                summary: summarize(&note.short_text),
                date,
                image: note.image.map(|image| launcher_image(&image)),
                first_seen: now,
            }
        })
        .collect();

    Ok((items, recent_versions))
}

async fn fetch_bedrock_patch_notes() -> crate::Result<Vec<MinecraftNewsItem>> {
    let notes: Vec<PatchNote> =
        get_entries(&format!("{LAUNCHER_CONTENT}/v2/bedrockPatchNotes.json"))
            .await?;

    let mut notes: Vec<(PatchNote, DateTime<Utc>)> = notes
        .into_iter()
        .filter(|note| note.patch_note_type.as_deref() == Some("retail"))
        .filter_map(|note| {
            let date = parse_date(&note.date)?;
            Some((note, date))
        })
        .collect();
    notes.sort_by(|a, b| b.1.cmp(&a.1));

    Ok(notes
        .into_iter()
        .take(BEDROCK_PATCH_NOTES_LIMIT)
        .map(|(note, date)| {
            let title = if note.title.starts_with(&note.version) {
                format!("Bedrock Edition {}", note.title)
            } else {
                note.title
            };
            MinecraftNewsItem {
                id: format!("bedrock-{}", note.id),
                kind: NewsKind::Bedrock,
                title,
                summary: summarize(&note.short_text),
                date,
                url: BEDROCK_CHANGELOGS.to_string(),
                image: note.image.map(|image| launcher_image(&image)),
                first_seen: Utc::now(),
            }
        })
        .collect())
}

async fn fetch_articles() -> crate::Result<Vec<MinecraftNewsItem>> {
    let articles: Vec<LauncherArticle> =
        get_entries(&format!("{LAUNCHER_CONTENT}/v2/news.json")).await?;

    Ok(articles
        .into_iter()
        .filter(is_game_news)
        .filter_map(|article| {
            let date = parse_date(&article.date)?;
            let image = article
                .news_page_image
                .or(article.play_page_image)
                .map(|image| launcher_image(&image));
            Some(MinecraftNewsItem {
                id: format!("article-{}", article.id),
                kind: NewsKind::Announcement,
                title: article.title.trim().to_string(),
                summary: summarize(&article.text),
                date,
                url: article
                    .read_more_link
                    .replace("?OCID=Launcher", "")
                    .replace("&OCID=Launcher", ""),
                image,
                first_seen: Utc::now(),
            })
        })
        .collect())
}

/// Keeps official game announcements and drops store promotions, add-ons and
/// spin-off games.
fn is_game_news(article: &LauncherArticle) -> bool {
    const GAME_TOPICS: &[&str] = &[
        "update",
        "game drop",
        "drop",
        "minecraft live",
        "snapshot",
        "pre-release",
        "release candidate",
        "preview",
        "beta",
        "patch",
        "available now",
        "release date",
        "changelog",
        "vibrant visuals",
        "java edition",
        "bedrock edition",
    ];
    const PROMOTIONS: &[&str] = &[
        "sale",
        "marketplace",
        "add-on",
        "add on",
        "realms",
        "merch",
        "dlc",
        "movie",
        "minecoin",
        "skin pack",
        "texture pack",
        "sound effects pack",
        "dungeons",
        "legends",
        "server tab",
        "giveaway",
        "x minecraft",
    ];

    if !article.category.starts_with("Minecraft: Java Edition")
        && article.category != "Minecraft for Windows"
    {
        return false;
    }
    let is_game = article
        .news_type
        .iter()
        .any(|kind| kind == "Java" || kind == "Bedrock");
    if !is_game {
        return false;
    }

    let title = article.title.to_lowercase();
    let text = format!("{title} {}", article.text.to_lowercase());
    if PROMOTIONS.iter().any(|word| text.contains(word)) {
        return false;
    }
    GAME_TOPICS.iter().any(|topic| text.contains(topic))
}

fn java_article_url(version: &str, kind: NewsKind) -> String {
    let slug = |value: &str| value.replace('.', "-");
    let path = match kind {
        NewsKind::Release
            if version.chars().all(|c| c.is_ascii_digit() || c == '.') =>
        {
            Some(format!("minecraft-java-edition-{}", slug(version)))
        }
        NewsKind::ReleaseCandidate => {
            version.split_once("-rc-").map(|(base, number)| {
                format!("minecraft-{}-release-candidate-{number}", slug(base))
            })
        }
        NewsKind::PreRelease => {
            version.split_once("-pre-").map(|(base, number)| {
                format!("minecraft-{}-pre-release-{number}", slug(base))
            })
        }
        NewsKind::Snapshot => {
            version.split_once("-snapshot-").map(|(base, number)| {
                format!("minecraft-{}-snapshot-{number}", slug(base))
            })
        }
        _ => None,
    };
    path.map(|path| format!("https://www.minecraft.net/en-us/article/{path}"))
        .unwrap_or_else(|| ARTICLES.to_string())
}

fn launcher_image(image: &LauncherImage) -> String {
    if image.url.starts_with("https://") {
        image.url.clone()
    } else {
        format!("{LAUNCHER_CONTENT}{}", image.url)
    }
}

#[derive(Deserialize)]
struct MojiraSearch {
    #[serde(default)]
    issues: Vec<MojiraIssue>,
}

#[derive(Deserialize)]
struct MojiraIssue {
    key: String,
    fields: Value,
}

async fn fetch_bug_tracker_issues() -> crate::Result<Vec<CriticalIssue>> {
    let searches = MOJIRA_SEARCH_TERMS.iter().map(|term| {
        let body = serde_json::json!({
            "advanced": false,
            "search": term,
            "project": "MC",
            "isForge": false,
            "filter": "open",
            "sortField": "priority",
            "sortAsc": false,
            "page": 0,
            "maxResults": 50,
        });
        async move { post_json::<MojiraSearch>(MOJIRA_SEARCH, &body).await }
    });
    let mut issues = Vec::new();
    let mut reached = false;
    let mut last_error = None;
    for result in futures::future::join_all(searches).await {
        match result {
            Ok(search) => {
                reached = true;
                issues.extend(search.issues);
            }
            Err(error) => last_error = Some(error),
        }
    }
    if !reached && let Some(error) = last_error {
        return Err(error);
    }

    let mut keys = HashSet::new();
    Ok(issues
        .into_iter()
        .filter(|issue| keys.insert(issue.key.clone()))
        .filter_map(critical_bug)
        .collect())
}

/// Turns a bug report into a critical issue when Mojang rated it as very
/// important, or as important with a confirmed crash, failure to start,
/// data loss or broken rendering.
fn critical_bug(issue: MojiraIssue) -> Option<CriticalIssue> {
    const SEVERE_PROBLEMS: &[&str] = &[
        "crash",
        "does not start",
        "doesn't start",
        "won't start",
        "fails to start",
        "fails to launch",
        "unable to launch",
        "cannot launch",
        "can't launch",
        "not launching",
        "on startup",
        "corrupt",
        "data loss",
        "deleted",
        "truncates",
        "black screen",
        "white screen",
        "invisible",
        "not rendered",
        "freezes",
    ];

    let fields = &issue.fields;
    let option_value = |field: &str| {
        fields
            .get(field)
            .and_then(|value| value.get("value"))
            .and_then(Value::as_str)
    };
    let priority = option_value("customfield_10049")?;
    let confirmation = option_value("customfield_10054").unwrap_or_default();
    let resolved = fields
        .get("resolution")
        .is_some_and(|value| !value.is_null());
    if resolved || confirmation == "Unconfirmed" {
        return None;
    }

    let title = fields.get("summary")?.as_str()?.trim().to_string();
    let categories: Vec<&str> = fields
        .get("customfield_10055")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.get("value")?.as_str())
                .collect()
        })
        .unwrap_or_default();
    let lower_title = title.to_lowercase();
    let severe = categories.contains(&"Crash")
        || SEVERE_PROBLEMS
            .iter()
            .any(|word| lower_title.contains(word));
    let confirmed = matches!(confirmation, "Confirmed" | "Community Consensus");

    let severity = match priority {
        "Very Important" if confirmed => IssueSeverity::Critical,
        "Very Important" => IssueSeverity::High,
        "Important" if severe && confirmed => IssueSeverity::High,
        _ => return None,
    };

    let names = |field: &str| -> Vec<String> {
        fields
            .get(field)
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(|value| value.get("name")?.as_str())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut affected_versions = names("versions");
    let keep = affected_versions.len().saturating_sub(4);
    affected_versions.drain(..keep);
    let fix_versions = names("fixVersions");

    let date = fields
        .get("created")
        .and_then(Value::as_str)
        .and_then(parse_date)?;
    let updated = fields
        .get("updated")
        .and_then(Value::as_str)
        .and_then(parse_date)
        .unwrap_or(date);

    let description =
        fields.get("description").map(adf_text).unwrap_or_default();

    Some(CriticalIssue {
        url: format!("https://bugs.mojang.com/browse/MC/issues/{}", issue.key),
        id: issue.key,
        source: IssueSource::BugTracker,
        title,
        summary: summarize(&description),
        severity,
        status: (!confirmation.is_empty()).then(|| confirmation.to_string()),
        affected_versions,
        cause: None,
        fix: (!fix_versions.is_empty()).then_some(IssueFix::FixedIn {
            versions: fix_versions,
        }),
        date,
        updated,
        first_seen: Utc::now(),
    })
}

/// Keeps bug reports that affect current versions, so old reports are not
/// shown as current. Critical reports may affect any recent version, others
/// must affect a recent full release, not only snapshots.
fn affects_current_versions(
    issue: &CriticalIssue,
    recent_versions: Option<&RecentVersions>,
    now: DateTime<Utc>,
) -> bool {
    let Some(recent) = recent_versions.filter(|recent| !recent.all.is_empty())
    else {
        return now - issue.updated < RECENT_VERSIONS_WINDOW;
    };
    let versions = match issue.severity {
        IssueSeverity::Critical => &recent.all,
        IssueSeverity::High => &recent.releases,
    };
    issue
        .affected_versions
        .iter()
        .any(|version| versions.contains(&normalize_version(version)))
}

/// Maps both bug tracker names such as `26.4 Release Candidate 2` and patch
/// note versions such as `26.4-rc-2` to one form.
fn normalize_version(version: &str) -> String {
    version
        .to_lowercase()
        .replace(" release candidate ", "-rc-")
        .replace(" pre-release ", "-pre-")
        .replace(" snapshot ", "-snapshot-")
        .trim()
        .to_string()
}

/// Extracts plain text from an Atlassian document.
fn adf_text(node: &Value) -> String {
    fn walk(node: &Value, out: &mut String) {
        if let Some(text) = node.get("text").and_then(Value::as_str) {
            out.push_str(text);
        }
        match node.get("type").and_then(Value::as_str) {
            Some("hardBreak") => out.push(' '),
            Some("codeBlock") => return,
            _ => {}
        }
        if let Some(children) = node.get("content").and_then(Value::as_array) {
            for child in children {
                walk(child, out);
            }
            if matches!(
                node.get("type").and_then(Value::as_str),
                Some("paragraph" | "heading" | "listItem")
            ) {
                out.push(' ');
            }
        }
    }

    let mut out = String::new();
    walk(node, &mut out);
    out
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NvdSearch {
    #[serde(default)]
    vulnerabilities: Vec<NvdEntry>,
}

#[derive(Deserialize)]
struct NvdEntry {
    cve: Value,
}

async fn fetch_vulnerabilities() -> crate::Result<Vec<CriticalIssue>> {
    let search: NvdSearch = get_json(NVD_SEARCH).await?;
    let now = Utc::now();
    Ok(search
        .vulnerabilities
        .into_iter()
        .filter_map(|entry| critical_vulnerability(&entry.cve))
        .filter(|issue| now - issue.date < VULNERABILITY_WINDOW)
        .collect())
}

/// Turns a CVE into a critical issue when it is rated high or critical and
/// affects Minecraft itself, not third party servers, plugins or launchers.
fn critical_vulnerability(cve: &Value) -> Option<CriticalIssue> {
    let id = cve.get("id")?.as_str()?.to_string();
    if cve.get("vulnStatus").and_then(Value::as_str) == Some("Rejected") {
        return None;
    }

    let matches: Vec<&Value> = cve
        .get("configurations")?
        .as_array()?
        .iter()
        .filter_map(|config| config.get("nodes")?.as_array())
        .flatten()
        .filter_map(|node| node.get("cpeMatch")?.as_array())
        .flatten()
        .filter(|cpe| {
            cpe.get("vulnerable").and_then(Value::as_bool) == Some(true)
        })
        .filter(|cpe| {
            let criteria = cpe
                .get("criteria")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let mut parts = criteria.split(':').skip(3);
            let vendor = parts.next().unwrap_or_default();
            let product = parts.next().unwrap_or_default();
            matches!(vendor, "mojang" | "microsoft" | "minecraft")
                && product.starts_with("minecraft")
        })
        .collect();
    if matches.is_empty() {
        return None;
    }

    let metrics = cve.get("metrics")?.as_object()?;
    let severity = ["cvssMetricV40", "cvssMetricV31", "cvssMetricV30"]
        .iter()
        .filter_map(|key| metrics.get(*key)?.as_array())
        .flatten()
        .find_map(|metric| {
            metric
                .get("cvssData")?
                .get("baseSeverity")?
                .as_str()
                .map(str::to_string)
        })?;
    let severity = match severity.as_str() {
        "CRITICAL" => IssueSeverity::Critical,
        "HIGH" => IssueSeverity::High,
        _ => return None,
    };

    let description = cve
        .get("descriptions")?
        .as_array()?
        .iter()
        .find(|description| {
            description.get("lang").and_then(Value::as_str) == Some("en")
        })?
        .get("value")?
        .as_str()?
        .to_string();

    let mut affected_versions = Vec::new();
    let mut fixed_versions = Vec::new();
    for cpe in &matches {
        let criteria = cpe
            .get("criteria")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let parts: Vec<&str> = criteria.split(':').collect();
        let product = parts.get(4).copied().unwrap_or_default();
        let product = match product {
            "minecraft" => "Minecraft".to_string(),
            other => other.replace('_', " "),
        };
        let edition = parts
            .get(9)
            .filter(|edition| !matches!(**edition, "*" | "-"))
            .map(|edition| format!(" ({edition})"))
            .unwrap_or_default();
        let bound = |key: &str| cpe.get(key).and_then(Value::as_str);

        let range = if let Some(end) = bound("versionEndExcluding") {
            fixed_versions.push(format!("{product}{edition} {end}"));
            Some(format!("{product}{edition} < {end}"))
        } else if let Some(end) = bound("versionEndIncluding") {
            Some(format!("{product}{edition} ≤ {end}"))
        } else {
            match parts.get(5).copied() {
                Some("*" | "-") | None => Some(format!("{product}{edition}")),
                Some(version) => Some(format!("{product}{edition} {version}")),
            }
        };
        if let Some(range) = range
            && !affected_versions.contains(&range)
            && affected_versions.len() < 4
        {
            affected_versions.push(range);
        }
    }

    let references: Vec<(&str, Vec<&str>)> = cve
        .get("references")
        .and_then(Value::as_array)
        .map(|references| {
            references
                .iter()
                .filter_map(|reference| {
                    let url = reference.get("url")?.as_str()?;
                    let tags = reference
                        .get("tags")
                        .and_then(Value::as_array)
                        .map(|tags| {
                            tags.iter().filter_map(Value::as_str).collect()
                        })
                        .unwrap_or_default();
                    Some((url, tags))
                })
                .collect()
        })
        .unwrap_or_default();
    let has_tag = |tag: &str| {
        references
            .iter()
            .find(|(_, tags)| tags.contains(&tag))
            .map(|(url, _)| url.to_string())
    };
    let advisory = has_tag("Vendor Advisory");
    let patch = has_tag("Patch");

    let fix = if !fixed_versions.is_empty() {
        Some(IssueFix::UpdateTo {
            versions: fixed_versions,
        })
    } else if patch.is_some() || advisory.is_some() {
        Some(IssueFix::VendorAdvisory)
    } else {
        None
    };

    let cause = cve
        .get("weaknesses")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|weakness| weakness.get("description")?.as_array())
        .flatten()
        .filter_map(|description| description.get("value")?.as_str())
        .find(|value| value.starts_with("CWE-"))
        .map(str::to_string);

    let date = parse_date(cve.get("published")?.as_str()?)?;
    let updated = cve
        .get("lastModified")
        .and_then(Value::as_str)
        .and_then(parse_date)
        .unwrap_or(date);

    Some(CriticalIssue {
        title: format!("{id}: {}", vulnerability_title(&description)),
        url: advisory.or(patch).unwrap_or_else(|| {
            format!("https://nvd.nist.gov/vuln/detail/{id}")
        }),
        id,
        source: IssueSource::Vulnerability,
        summary: summarize(&description),
        severity,
        status: cve
            .get("vulnStatus")
            .and_then(Value::as_str)
            .map(str::to_string),
        affected_versions,
        cause,
        fix,
        date,
        updated,
        first_seen: Utc::now(),
    })
}

fn vulnerability_title(description: &str) -> String {
    let first_sentence = description
        .split(". ")
        .next()
        .unwrap_or(description)
        .trim_end_matches('.');
    truncate(first_sentence, 90)
}

fn summarize(text: &str) -> String {
    let text = strip_html(text);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate(&text, SUMMARY_LENGTH)
}

fn truncate(text: &str, length: usize) -> String {
    if text.chars().count() <= length {
        return text.to_string();
    }
    let cut: String = text.chars().take(length).collect();
    let cut = cut
        .rsplit_once(' ')
        .map(|(start, _)| start)
        .unwrap_or(&cut)
        .trim_end_matches([',', '.', ';', ':']);
    format!("{cut}…")
}

fn strip_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn parse_date(value: &str) -> Option<DateTime<Utc>> {
    if let Ok(date) = DateTime::parse_from_rfc3339(value) {
        return Some(date.with_timezone(&Utc));
    }
    if let Ok(date) = DateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f%z")
    {
        return Some(date.with_timezone(&Utc));
    }
    if let Ok(date) =
        NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f")
    {
        return Some(date.and_utc());
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .and_then(|date| date.and_hms_opt(12, 0, 0))
        .map(|date| date.and_utc())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_minecraft_net_links_for_java_versions() {
        assert_eq!(
            java_article_url("26.4.1", NewsKind::Release),
            "https://www.minecraft.net/en-us/article/minecraft-java-edition-26-4-1"
        );
        assert_eq!(
            java_article_url("26.4.1-rc-4", NewsKind::ReleaseCandidate),
            "https://www.minecraft.net/en-us/article/minecraft-26-4-1-release-candidate-4"
        );
        assert_eq!(
            java_article_url("26.4-pre-3", NewsKind::PreRelease),
            "https://www.minecraft.net/en-us/article/minecraft-26-4-pre-release-3"
        );
        assert_eq!(
            java_article_url("26.4-snapshot-7", NewsKind::Snapshot),
            "https://www.minecraft.net/en-us/article/minecraft-26-4-snapshot-7"
        );
        assert_eq!(java_article_url("24w33a", NewsKind::Snapshot), ARTICLES);
    }

    #[test]
    fn matches_bug_tracker_and_patch_note_versions() {
        assert_eq!(
            normalize_version("26.4 Release Candidate 2"),
            normalize_version("26.4-rc-2")
        );
        assert_eq!(
            normalize_version("26.4 Snapshot 5"),
            normalize_version("26.4-snapshot-5")
        );
        assert_eq!(
            normalize_version("26.4 Pre-Release 3"),
            normalize_version("26.4-pre-3")
        );
    }

    #[test]
    fn parses_feed_dates() {
        assert!(parse_date("2026-12-17").is_some());
        assert!(parse_date("2026-12-17T14:36:40.000Z").is_some());
        assert!(parse_date("2026-12-20T09:05:15.650-0800").is_some());
        assert!(parse_date("2026-07-14T18:18:11.723").is_some());
    }

    #[test]
    fn keeps_only_severe_confirmed_bugs() {
        let issue =
            |priority: &str, confirmation: &str, summary: &str| MojiraIssue {
                key: "MC-1".to_string(),
                fields: serde_json::json!({
                    "summary": summary,
                    "customfield_10049": { "value": priority },
                    "customfield_10054": { "value": confirmation },
                    "customfield_10055": [],
                    "created": "2026-12-01T10:00:00.000+0000",
                    "versions": [{ "name": "26.4.1" }],
                }),
            };
        assert!(
            critical_bug(issue("Important", "Confirmed", "The game crashes"))
                .is_some()
        );
        assert!(
            critical_bug(issue("Important", "Plausible", "The game crashes"))
                .is_none()
        );
        assert!(
            critical_bug(issue("Important", "Confirmed", "Typo in a string"))
                .is_none()
        );
        assert!(
            critical_bug(issue("Normal", "Confirmed", "The game crashes"))
                .is_none()
        );
        assert_eq!(
            critical_bug(issue("Very Important", "Confirmed", "Lighting"))
                .map(|issue| issue.severity),
            Some(IssueSeverity::Critical)
        );
        assert_eq!(
            critical_bug(issue("Very Important", "Plausible", "Lighting"))
                .map(|issue| issue.severity),
            Some(IssueSeverity::High)
        );
        assert!(
            critical_bug(issue("Very Important", "Unconfirmed", "Crash"))
                .is_none()
        );
    }

    #[test]
    fn ignores_vulnerabilities_in_third_party_software() {
        let cve = |vendor_product: &str| {
            serde_json::json!({
                "id": "CVE-2026-1",
                "published": "2026-12-01T00:00:00.000",
                "descriptions": [{ "lang": "en", "value": "Overflow. More." }],
                "metrics": { "cvssMetricV31": [{ "cvssData": { "baseSeverity": "CRITICAL" } }] },
                "configurations": [{ "nodes": [{ "cpeMatch": [{
                    "vulnerable": true,
                    "criteria": format!("cpe:2.3:a:{vendor_product}:-:*:*:*:*:*:*:*"),
                }] }] }],
                "references": [],
            })
        };
        assert!(
            critical_vulnerability(&cve(
                "microsoft:minecraft_bedrock_dedicated_server"
            ))
            .is_some()
        );
        assert!(critical_vulnerability(&cve("namelessmc:nameless")).is_none());
    }
}
