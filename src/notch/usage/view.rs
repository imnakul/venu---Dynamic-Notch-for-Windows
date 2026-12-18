use super::{now, report, Limit, Profile, DAY};
use crate::config::UsageConfig;
use crate::notch::notify::{usage_store, UsageSnapshot};

#[derive(Default)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub percent: Option<f32>,
    pub hint: String,
}

#[derive(Default)]
pub struct Column {
    pub title: String,
    pub source: String,
    pub rows: Vec<Row>,
    pub footer: String,
}

fn tokens(n: u64) -> String {
    for (factor, suffix) in [(1_000_000_000, "B"), (1_000_000, "M"), (1_000, "K")] {
        if n >= factor {
            let v = n as f64 / factor as f64;
            return if v >= 100.0 {
                format!("{v:.0}{suffix}")
            } else {
                format!("{v:.1}{suffix}")
            };
        }
    }
    n.to_string()
}

fn duration(secs: u64) -> String {
    let mins = secs.div_ceil(60);
    match mins {
        0..60 => format!("{mins}m"),
        60..1440 => format!("{}h {}m", mins / 60, mins % 60),
        _ => format!("{}d {}h", mins / 1440, mins / 60 % 24),
    }
}

fn age(at: u64, ts: u64) -> String {
    let elapsed = at.saturating_sub(ts);
    if elapsed < 60 {
        "Just now".into()
    } else {
        format!("{} ago", duration(elapsed / 60 * 60))
    }
}

fn limit_row(l: Limit, at: u64) -> Row {
    let m = l.window_minutes;
    let period = if m.is_multiple_of(1440) {
        format!("{}d", m / 1440)
    } else if m.is_multiple_of(60) {
        format!("{}h", m / 60)
    } else {
        format!("{m}m")
    };
    Row {
        label: format!("{period} used"),
        value: format!("{:.0}%", l.used_percent),
        percent: Some(l.used_percent),
        hint: if l.resets_at == 0 {
            String::new()
        } else {
            format!("Resets in {}", duration(l.resets_at.saturating_sub(at)))
        },
    }
}

fn column(
    i: usize,
    p: &Profile,
    at: u64,
    hook: &UsageSnapshot,
    waiting: &str,
    extra: bool,
) -> Column {
    let mut c = Column {
        title: match (i, extra) {
            (0, false) => "Claude Code",
            (1, false) => "Codex",
            (0, _) => "Claude 1",
            (1, _) => "Codex 1",
            (2, _) => "Claude 2",
            _ => "Codex 2",
        }
        .into(),
        ..Default::default()
    };
    let mut limits = p.limits;
    let mut ts = p.reported;
    if i == 0 && hook.updated_at_secs > 0 && at.saturating_sub(hook.updated_at_secs) < DAY {
        ts = hook.updated_at_secs;
        limits = [
            (300, hook.rate_5h_pct, &hook.rate_5h_resets_at),
            (10080, hook.rate_7d_pct, &hook.rate_7d_resets_at),
        ]
        .map(|(window_minutes, pct, reset)| {
            let resets_at = reset.unwrap_or(0);
            pct.filter(|_| resets_at > at || (resets_at == 0 && at.saturating_sub(ts) < 900))
                .map(|used_percent| Limit {
                    window_minutes,
                    used_percent,
                    resets_at,
                })
        });
        let mut parts = Vec::new();
        if let Some(v) = hook.context_used_pct {
            parts.push(format!("Context {v:.0}%"))
        }
        if let Some(v) = hook.cost_usd {
            parts.push(format!("${v:.2} session"))
        }
        c.footer = parts.join("  ·  ");
    }
    for l in limits
        .into_iter()
        .flatten()
        .filter(|l| l.resets_at == 0 || l.resets_at > at)
    {
        c.rows.push(limit_row(l, at));
    }
    if !c.rows.is_empty() {
        c.source = format!(
            "{} · {}",
            if p.live {
                "Online"
            } else if i == 0 {
                "Status line"
            } else {
                "Local"
            },
            age(at, ts)
        );
        if c.footer.is_empty() && p.latest > 0 {
            c.footer = format!(
                "{} tokens in 24h   ·   {} in 7d",
                tokens(p.day),
                tokens(p.week)
            );
        }
    } else if p.latest > 0 {
        c.source = format!("Local · {}", age(at, p.latest));
        for (label, n) in [("24h tokens", p.day), ("7d tokens", p.week)] {
            c.rows.push(Row {
                label: label.into(),
                value: tokens(n),
                ..Default::default()
            });
        }
        if c.footer.is_empty() {
            c.footer = p.issue.unwrap_or("Includes cached input").into();
        }
    } else if i == 0 && !c.footer.is_empty() && hook.context_used_pct.is_some() {
        c.source = age(at, ts);
        let pct = hook.context_used_pct.unwrap_or_default();
        c.rows.push(Row {
            label: "Context".into(),
            value: format!("{pct:.0}%"),
            percent: Some(pct),
            hint: String::new(),
        });
        c.footer = hook
            .cost_usd
            .map(|v| format!("${v:.2} session"))
            .unwrap_or_default();
    } else if !c.footer.is_empty() {
        c.source = age(at, ts);
        c.rows.push(Row {
            label: std::mem::take(&mut c.footer),
            ..Default::default()
        });
    } else {
        c.rows.push(Row {
            label: p.issue.unwrap_or(waiting).into(),
            ..Default::default()
        });
    }
    c
}

pub struct View {
    pub columns: Vec<(usize, Column)>,
    pub disabled: bool,
}

impl View {
    pub fn current(cfg: &UsageConfig) -> Self {
        let data = report(cfg);
        let hook = usage_store().read().clone();
        let at = now();
        let waiting = if !cfg.local {
            "Local reading is off"
        } else if !data.ready {
            "Reading sessions…"
        } else {
            "No activity in 7 days"
        };
        let extras = [
            cfg.local && !cfg.claude_projects.is_empty(),
            cfg.local && !cfg.codex_sessions.is_empty(),
        ];
        let columns = data
            .profiles
            .iter()
            .enumerate()
            .filter(|(i, _)| *i < 2 || extras[i % 2])
            .map(|(i, p)| (i, column(i, p, at, &hook, waiting, extras[i % 2])))
            .collect();
        Self {
            columns,
            disabled: !cfg.local
                && (hook.updated_at_secs == 0 || at.saturating_sub(hook.updated_at_secs) >= DAY),
        }
    }
    pub fn pill(&self, wide: bool) -> String {
        let mut parts = Vec::new();
        for (i, c) in self.columns.iter().take(2) {
            let Some(r) = c.rows.first().filter(|r| !r.value.is_empty()) else {
                continue;
            };
            let name = if *i == 0 { "Claude" } else { "Codex" };
            let period = r.label.split_whitespace().next().unwrap_or_default();
            parts.push((name, period, r.value.as_str()));
        }
        match parts.as_slice() {
            [(a, x, v), (b, y, w)] if wide => format!("{a} {x} {v}   ·   {b} {y} {w}"),
            [(a, _, v), (b, _, w)] => format!("{a} {v}  ·  {b} {w}"),
            [(a, x, v)] => format!("{a} {x} {v}"),
            _ => "AI usage".into(),
        }
    }
}
