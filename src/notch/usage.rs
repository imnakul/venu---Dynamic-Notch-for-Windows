//! Read only while the widget is visible. No transcript content enters the cache.
use crate::config::UsageConfig;
use parking_lot::Mutex;
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::mpsc::{self, Sender},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod live;
pub mod view;

const DAY: u64 = 86400;
const WEEK: u64 = 7 * DAY;
const MAX_LINE: u64 = 4 * 1024 * 1024;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Copy, Default, Debug, Deserialize, PartialEq)]
pub struct Limit {
    #[serde(alias = "windowDurationMins")]
    pub window_minutes: u64,
    #[serde(alias = "usedPercent")]
    pub used_percent: f32,
    #[serde(alias = "resetsAt")]
    pub resets_at: u64,
}

#[derive(Default, Deserialize)]
struct Limits {
    #[serde(default, alias = "limitId")]
    limit_id: Option<String>,
    primary: Option<Limit>,
    secondary: Option<Limit>,
}

impl Limits {
    fn current(&self, at: u64) -> [Option<Limit>; 2] {
        if self.limit_id.as_deref().is_some_and(|id| id != "codex") {
            return [None; 2];
        }
        [self.primary, self.secondary].map(|l| {
            l.filter(|v| v.resets_at > at && v.window_minutes > 0 && v.used_percent.is_finite())
        })
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Profile {
    pub day: u64,
    pub week: u64,
    pub latest: u64,
    pub limits: [Option<Limit>; 2],
    pub reported: u64,
    pub live: bool,
    pub issue: Option<&'static str>,
}

#[derive(Default, Clone, PartialEq)]
pub struct Report {
    // Primary Claude and Codex, then their optional second profiles.
    pub profiles: [Profile; 4],
    pub ready: bool,
}

#[derive(Default)]
struct State {
    tx: Option<Sender<UsageConfig>>,
    config: Option<UsageConfig>,
    requested: Option<Instant>,
    revision: u64,
    report: Report,
}

static STATE: std::sync::LazyLock<Mutex<State>> = std::sync::LazyLock::new(Default::default);

pub fn report(cfg: &UsageConfig) -> Report {
    let state = STATE.lock();
    if cfg.local && state.config.as_ref() == Some(cfg) {
        state.report.clone()
    } else {
        Report::default()
    }
}

fn publish(cfg: &UsageConfig, report: &Report) -> bool {
    let mut s = STATE.lock();
    if s.config.as_ref() != Some(cfg) {
        return false;
    }
    if s.report != *report {
        s.report = report.clone();
        s.revision += 1;
    }
    true
}

pub fn revision(cfg: &UsageConfig, visible: bool) -> u64 {
    let mut s = STATE.lock();
    if !cfg.local {
        if s.config.is_some() {
            *s = State::default();
        }
    } else if visible {
        if s.config.as_ref() != Some(cfg) {
            s.config = Some(cfg.clone());
            s.requested = None;
            s.report = Report::default();
            s.revision += 1;
        }
        if s.requested
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(15))
        {
            s.requested = Some(Instant::now());
            if s.tx.as_ref().is_none_or(|tx| tx.send(cfg.clone()).is_err()) {
                let (tx, rx) = mpsc::channel();
                if std::thread::Builder::new()
                    .name("AI usage".into())
                    .spawn(move || {
                        let mut reader = Reader::default();
                        while let Ok(cfg) = rx.recv() {
                            if STATE.lock().config.as_ref() != Some(&cfg) {
                                continue;
                            }
                            let report = reader.scan(&cfg, now());
                            publish(&cfg, &report);
                        }
                    })
                    .is_ok()
                {
                    let _ = tx.send(cfg.clone());
                    s.tx = Some(tx);
                }
            }
        }
    }
    if visible {
        s.revision
            .wrapping_add(super::notify::usage_revision())
            .wrapping_add(now() / 60)
    } else {
        0
    }
}

#[derive(Default)]
struct Reader {
    files: HashMap<PathBuf, History>,
    checked: Option<Instant>,
    live: Option<(u64, Limits)>,
}

fn history_dir(env: &str, home: &str, folder: &str) -> Option<PathBuf> {
    std::env::var_os(env)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| dirs::home_dir().map(|p| p.join(home)))
        .map(|p| p.join(folder))
}

impl Reader {
    fn scan(&mut self, cfg: &UsageConfig, at: u64) -> Report {
        let dirs = [
            history_dir("CLAUDE_CONFIG_DIR", ".claude", "projects"),
            history_dir("CODEX_HOME", ".codex", "sessions"),
            Some(PathBuf::from(&cfg.claude_projects)),
            Some(PathBuf::from(&cfg.codex_sessions)),
        ];
        let mut report = self.local(&dirs, at);
        if cfg.live_codex {
            if self
                .checked
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(300))
            {
                if STATE.lock().config.as_ref() != Some(cfg) {
                    return report;
                }
                if self.checked.is_none() && !publish(cfg, &report) {
                    return report;
                }
                self.checked = Some(Instant::now());
                self.live = live::read().map(|l| (now(), l));
            }
            let p = &mut report.profiles[1];
            if let Some((ts, l)) = &self.live {
                let current = l.current(at);
                if *ts >= p.reported && current.iter().any(Option::is_some) {
                    p.reported = *ts;
                    p.limits = current;
                    p.live = true;
                    p.issue = None;
                }
            }
        } else {
            self.live = None;
            self.checked = None;
        }
        report
    }

    fn local(&mut self, dirs: &[Option<PathBuf>; 4], at: u64) -> Report {
        let mut report = Report {
            ready: true,
            ..Default::default()
        };
        let mut old = std::mem::take(&mut self.files);
        let mut roots = Vec::new();
        for (i, p) in report.profiles.iter_mut().enumerate() {
            let Some(dir) = dirs[i].as_ref().filter(|d| d.is_absolute()) else {
                continue;
            };
            let Ok(root) = dir.canonicalize() else {
                p.issue = Some("Folder unavailable");
                continue;
            };
            if roots
                .iter()
                .any(|r: &PathBuf| root.starts_with(r) || r.starts_with(&root))
            {
                p.issue = Some("Choose a separate folder");
                continue;
            }
            let mut records = HashMap::new();
            let mut paths = Vec::new();
            collect(&root, 0, at.saturating_sub(WEEK), &mut paths);
            roots.push(root);
            for (path, meta) in paths {
                let mut file = old.remove(&path).unwrap_or_default();
                if file.update(&path, &meta, i % 2 == 0, at).is_err() {
                    p.issue = Some("Incomplete history");
                }
                if file.reported > p.reported {
                    p.reported = file.reported;
                    p.limits = file.limits.current(at);
                }
                for (&key, &(ts, n)) in &file.records {
                    let value = records.entry(key).or_insert((0, 0));
                    if ts >= value.0 {
                        *value = (ts, n);
                    }
                }
                self.files.insert(path, file);
            }
            for (ts, n) in records.into_values() {
                if ts > at || at - ts >= WEEK {
                    continue;
                }
                p.latest = p.latest.max(ts);
                p.week = p.week.saturating_add(n);
                if at - ts < DAY {
                    p.day = p.day.saturating_add(n);
                }
            }
        }
        report
    }
}

fn collect(dir: &Path, depth: u8, since: u64, out: &mut Vec<(PathBuf, fs::Metadata)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ty) = entry.file_type() else { continue };
        let path = entry.path();
        if ty.is_dir() && depth < 6 {
            collect(&path, depth + 1, since, out);
        } else if ty.is_file() && path.extension().is_some_and(|x| x == "jsonl") {
            if let Ok(meta) = entry.metadata() {
                if meta
                    .modified()
                    .is_ok_and(|t| t >= UNIX_EPOCH + Duration::from_secs(since))
                {
                    out.push((path, meta));
                }
            }
        }
    }
}

#[derive(Default)]
struct History {
    offset: u64,
    modified: Option<SystemTime>,
    records: HashMap<u64, (u64, u64)>,
    limits: Limits,
    reported: u64,
}

fn timestamp(s: &str) -> Option<u64> {
    if !s.is_ascii() || !s.ends_with('Z') || s.len() < 20 {
        return None;
    }
    let part = |r: std::ops::Range<usize>| s[r].parse::<i64>().ok();
    let days = super::calendar::days_from_civil(part(0..4)?, part(5..7)?, part(8..10)?);
    (days * 86400 + part(11..13)? * 3600 + part(14..16)? * 60 + part(17..19)?)
        .try_into()
        .ok()
}

fn key(value: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

impl History {
    fn update(
        &mut self,
        path: &Path,
        meta: &fs::Metadata,
        claude: bool,
        at: u64,
    ) -> std::io::Result<()> {
        let modified = meta.modified().ok();
        if meta.len() < self.offset || (meta.len() == self.offset && modified != self.modified) {
            *self = Self::default();
        }
        self.records
            .retain(|_, (ts, _)| at.saturating_sub(*ts) < WEEK);
        if self.offset == meta.len() {
            return Ok(());
        }
        let mut f = File::open(path)?;
        f.seek(SeekFrom::Start(self.offset))?;
        let mut reader = BufReader::with_capacity(65536, f.take(meta.len() - self.offset));
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let mut n = reader.by_ref().take(MAX_LINE).read_until(b'\n', &mut buf)? as u64;
            if n == 0 {
                break;
            }
            if !buf.ends_with(b"\n") {
                if n < MAX_LINE {
                    break;
                }
                n += reader.skip_until(b'\n')? as u64;
            } else {
                self.ingest(&buf, claude, path, at);
            }
            self.offset += n;
        }
        self.modified = modified;
        Ok(())
    }

    fn ingest(&mut self, line: &[u8], claude: bool, path: &Path, at: u64) {
        // Deserialize only identifiers and counters, skipping all message content.
        if claude {
            #[derive(Deserialize)]
            struct Event {
                timestamp: String,
                message: Message,
                #[serde(rename = "requestId")]
                request: Option<String>,
            }
            #[derive(Deserialize)]
            struct Message {
                id: String,
                usage: Tokens,
            }
            #[derive(Deserialize)]
            struct Tokens {
                input_tokens: u64,
                output_tokens: u64,
                #[serde(default)]
                cache_read_input_tokens: u64,
                #[serde(default)]
                cache_creation_input_tokens: u64,
            }
            let Ok(e) = serde_json::from_slice::<Event>(line) else {
                return;
            };
            let Some(ts) = timestamp(&e.timestamp) else {
                return;
            };
            let u = e.message.usage;
            let count = u
                .input_tokens
                .saturating_add(u.output_tokens)
                .saturating_add(u.cache_read_input_tokens)
                .saturating_add(u.cache_creation_input_tokens);
            if count > 0 && at.saturating_sub(ts) < WEEK {
                self.records
                    .insert(key((e.message.id, e.request)), (ts, count));
            }
        } else {
            #[derive(Deserialize)]
            struct Event {
                timestamp: String,
                payload: Payload,
            }
            #[derive(Deserialize)]
            struct Payload {
                r#type: String,
                info: Option<Info>,
                rate_limits: Option<Limits>,
            }
            #[derive(Deserialize)]
            struct Info {
                total_token_usage: Tokens,
                last_token_usage: Tokens,
            }
            #[derive(Deserialize)]
            struct Tokens {
                total_tokens: u64,
            }
            let Ok(e) = serde_json::from_slice::<Event>(line) else {
                return;
            };
            if e.payload.r#type != "token_count" {
                return;
            }
            let Some(ts) = timestamp(&e.timestamp) else {
                return;
            };
            if ts > at || at - ts >= WEEK {
                return;
            }
            if let Some(info) = e.payload.info {
                self.records
                    .entry(key((path.file_name(), info.total_token_usage.total_tokens)))
                    .or_insert((ts, info.last_token_usage.total_tokens));
            }
            if let Some(l) = e.payload.rate_limits {
                if ts >= self.reported && l.current(ts).iter().any(Option::is_some) {
                    self.reported = ts;
                    self.limits = l;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
