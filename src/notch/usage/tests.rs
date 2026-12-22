use super::*;

#[test]
fn history_is_incremental_and_separate() {
    use std::io::Write;
    let base =
        std::env::temp_dir().join(format!("venu-usage-test-{}-{}", std::process::id(), now()));
    fs::create_dir(&base).unwrap();
    let dirs: [Option<PathBuf>; 4] = std::array::from_fn(|i| {
        let d = base.join(i.to_string());
        fs::create_dir(&d).unwrap();
        Some(d)
    });
    let path = |i: usize| dirs[i].as_ref().unwrap().join("session.jsonl");
    let claude = r#"{"timestamp":"2026-01-02T00:00:00.000Z","message":{"id":"msg","usage":{"input_tokens":11,"output_tokens":4,"cache_read_input_tokens":5,"cache_creation_input_tokens":2}}}"#;
    let codex = r#"{"timestamp":"2026-01-02T00:00:00Z","payload":{"type":"token_count","info":{"last_token_usage":{"total_tokens":25},"total_token_usage":{"total_tokens":500}},"rate_limits":{"primary":{"used_percent":35,"resets_at":1767320000,"window_minutes":300}}}}"#;
    fs::write(path(0), format!("{claude}\n{claude}\nbad line\n")).unwrap();
    fs::write(path(1), format!("{codex}\n{codex}\n")).unwrap();
    fs::write(path(2), format!("{}\n", claude.replace("11", "55"))).unwrap();
    fs::write(path(3), codex).unwrap();
    let at = timestamp("2026-01-02T00:00:00Z").unwrap();
    let mut reader = Reader::default();
    let r = reader.local(&dirs, at);
    assert_eq!(r.profiles[1].limits[0].unwrap().used_percent, 35.0);
    assert_eq!(r.profiles.map(|p| p.day), [22, 25, 66, 0]);
    fs::OpenOptions::new()
        .append(true)
        .open(path(3))
        .unwrap()
        .write_all(b"\n")
        .unwrap();
    let r = reader.local(&dirs, at + DAY);
    assert_eq!(r.profiles[1].limits, [None; 2]);
    assert_eq!(r.profiles[3].week, 25);
    assert_eq!(r.profiles[0].day, 0);
    fs::write(path(0), "").unwrap();
    assert_eq!(reader.local(&dirs, at).profiles[0].week, 0);
    assert_eq!(
        reader.local(&dirs, at + WEEK).profiles.map(|p| p.week),
        [0; 4]
    );
    for i in 0..4 {
        fs::remove_file(path(i)).unwrap();
        fs::remove_dir(path(i).parent().unwrap()).unwrap();
    }
    fs::remove_dir(base).unwrap();
}

#[test]
fn legacy_config_and_claude_payload() {
    let mut json = serde_json::to_value(crate::config::NotchConfig::default()).unwrap();
    json.as_object_mut().unwrap().remove("usage");
    let cfg: crate::config::NotchConfig = serde_json::from_value(json).unwrap();
    assert_eq!(cfg.usage, UsageConfig::default());
    let hook: crate::notch::notify::UsagePayload =
        serde_json::from_str(r#"{"rate_5h_resets_at":123,"rate_7d_resets_at":"456"}"#).unwrap();
    assert_eq!(
        (hook.rate_5h_resets_at, hook.rate_7d_resets_at),
        (Some(123), Some(456))
    );
}

#[test]
fn render_usage() {
    use crate::{
        config::{AppConfig, SlideKind},
        notch::preview::{Drive, Model, Renderer},
    };
    let mut cfg = AppConfig::default();
    cfg.notch.slides = vec![SlideKind::Usage];
    cfg.notch.usage.local = true;
    let mut renderer = Renderer::new().unwrap();
    let ts = now();
    for (name, w, h, open, multi) in [
        ("open", 760, 208, true, false),
        ("closed", 760, 208, false, false),
        ("four", 760, 208, true, true),
        ("small", 320, 120, true, false),
    ] {
        cfg.notch.expanded_width = w;
        cfg.notch.expanded_height = h;
        cfg.notch.usage.claude_projects = if multi { "two".into() } else { String::new() };
        cfg.notch.usage.codex_sessions = cfg.notch.usage.claude_projects.clone();
        let claude = Profile {
            latest: ts - 600,
            day: 1234567,
            week: 8732211,
            ..Default::default()
        };
        let codex = Profile {
            limits: [
                Some(Limit {
                    used_percent: 54.0,
                    resets_at: ts + 7410,
                    window_minutes: 300,
                }),
                Some(Limit {
                    used_percent: 79.0,
                    resets_at: ts + 283901,
                    window_minutes: 10080,
                }),
            ],
            reported: ts - 250,
            ..claude.clone()
        };
        {
            let mut s = STATE.lock();
            s.config = Some(cfg.notch.usage.clone());
            s.report = Report {
                ready: true,
                profiles: [claude.clone(), codex.clone(), claude, codex],
            };
        }
        let mut model = Model::new(&cfg);
        model.settle(
            &cfg,
            &Drive {
                resting: Some(SlideKind::Usage),
                open,
                ..Default::default()
            },
        );
        let geo = model.geometry(&cfg);
        let pic = renderer.render(&cfg, &mut model, &geo, 1.0).unwrap();
        assert!(pic.rgba.chunks_exact(4).any(|v| v[3] > 128));
        if let Some(dir) = std::env::var_os("VENU_USAGE_PREVIEW") {
            image::save_buffer(
                PathBuf::from(dir).join(format!("venu-usage-{name}.png")),
                pic.rgba,
                pic.size[0] as u32,
                pic.size[1] as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
    *STATE.lock() = State::default();
}
