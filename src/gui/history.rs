//! Undo and redo for settings edits: up to 50 field-level changes kept in
//! memory, one per gesture (a drag, a run of typing in one field, a click),
//! each holding every field that gesture changed. Undo refuses a change
//! when any of its fields no longer holds the value the change left there,
//! so an edit made elsewhere since is never overwritten.
//!
//! Files, consent, startup registration, read state and the chosen layout
//! are not settings edits and are left out.

use serde_json::Value;

use crate::config::AppConfig;

/// The most changes kept; the oldest goes first.
pub const LIMIT: usize = 50;

/// JSON paths that undo never touches.
const EXCLUDED: &[&[&str]] = &[
    &["settings_window", "view"],
    &["settings_window", "read_announcement_ids"],
    &["settings_window", "last_news_version"],
    &["settings_window", "dock_features_seen"],
    &["settings_window", "window_swipe_seen"],
    &["launch_on_startup"],
    &["notch", "notifications", "windows_listener_enabled"],
    &["wallpaper", "path"],
    &["notch", "shelf", "items"],
    &["notch", "shelf", "folder"],
    &["flash", "images"],
];

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub path: Vec<String>,
    pub before: Value,
    pub after: Value,
}

#[derive(Clone, Debug, PartialEq)]
struct Transaction {
    changes: Vec<Change>,
    gesture: Option<u64>,
}

/// Undo was refused: a field changed somewhere else since.
#[derive(Debug, PartialEq)]
pub struct Stale;

#[derive(Default)]
pub struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
}

fn excluded(path: &[String]) -> bool {
    EXCLUDED
        .iter()
        .any(|ex| ex.len() <= path.len() && ex.iter().zip(path).all(|(a, b)| *a == b))
}

/// Every leaf (or whole list) that differs between `before` and `after`.
pub fn diff(before: &Value, after: &Value) -> Vec<Change> {
    let mut out = Vec::new();
    walk(before, after, &mut Vec::new(), &mut out);
    out
}

fn walk(before: &Value, after: &Value, path: &mut Vec<String>, out: &mut Vec<Change>) {
    if before == after {
        return;
    }
    match (before, after) {
        (Value::Object(a), Value::Object(b)) => {
            let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                path.push(key.clone());
                walk(
                    a.get(key).unwrap_or(&Value::Null),
                    b.get(key).unwrap_or(&Value::Null),
                    path,
                    out,
                );
                path.pop();
            }
        }
        _ => out.push(Change {
            path: path.clone(),
            before: before.clone(),
            after: after.clone(),
        }),
    }
}

fn get<'a>(value: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(value, |v, key| v.get(key))
}

fn set(value: &mut Value, path: &[String], to: Value) {
    let mut v = value;
    for key in path {
        if !v.is_object() {
            return;
        }
        v = v
            .as_object_mut()
            .expect("checked above")
            .entry(key.clone())
            .or_insert(Value::Null);
    }
    *v = to;
}

impl History {
    /// Record what changed from `before` to `after`. Changes from the
    /// same `gesture` join the last entry. Returns whether anything was
    /// recorded.
    pub fn record(&mut self, before: &Value, after: &Value, gesture: Option<u64>) -> bool {
        let changes: Vec<Change> = diff(before, after)
            .into_iter()
            .filter(|c| !excluded(&c.path))
            .collect();
        if changes.is_empty() {
            return false;
        }
        self.redo.clear();
        if let Some(last) = self
            .undo
            .last_mut()
            .filter(|t| gesture.is_some() && t.gesture == gesture)
        {
            for change in changes {
                match last.changes.iter_mut().find(|c| c.path == change.path) {
                    Some(existing) => existing.after = change.after,
                    None => last.changes.push(change),
                }
            }
            last.changes.retain(|c| c.before != c.after);
            if last.changes.is_empty() {
                self.undo.pop();
            }
            return true;
        }
        self.undo.push(Transaction { changes, gesture });
        if self.undo.len() > LIMIT {
            self.undo.remove(0);
        }
        true
    }

    /// Put the last change back on `current`. `Ok(false)` when there is
    /// nothing to undo.
    pub fn undo(&mut self, current: &mut Value) -> Result<bool, Stale> {
        Self::step(&mut self.undo, &mut self.redo, current, true)
    }

    /// Apply the last undone change again.
    pub fn redo(&mut self, current: &mut Value) -> Result<bool, Stale> {
        Self::step(&mut self.redo, &mut self.undo, current, false)
    }

    fn step(
        from: &mut Vec<Transaction>,
        to: &mut Vec<Transaction>,
        current: &mut Value,
        backwards: bool,
    ) -> Result<bool, Stale> {
        let Some(mut t) = from.pop() else {
            return Ok(false);
        };
        fn expect(c: &Change, backwards: bool) -> &Value {
            if backwards {
                &c.after
            } else {
                &c.before
            }
        }
        if t.changes
            .iter()
            .any(|c| get(current, &c.path).unwrap_or(&Value::Null) != expect(c, backwards))
        {
            return Err(Stale);
        }
        for c in &t.changes {
            let value = if backwards { &c.before } else { &c.after };
            set(current, &c.path, value.clone());
        }
        // Never joins a later gesture once it has moved stacks.
        t.gesture = None;
        to.push(t);
        Ok(true)
    }

    #[cfg(test)]
    pub fn len(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }
}

/// Undo (or with `redo`, redo) the last settings edit on `cfg`. Returns
/// whether anything changed; a stale change is dropped and leaves `cfg` alone.
pub fn apply_history(cfg: &mut AppConfig, history: &mut History, redo: bool) -> bool {
    let Ok(mut value) = serde_json::to_value(&*cfg) else {
        return false;
    };
    let stepped = if redo {
        history.redo(&mut value)
    } else {
        history.undo(&mut value)
    };
    if stepped != Ok(true) {
        return false;
    }
    match serde_json::from_value::<AppConfig>(value) {
        Ok(mut next) => {
            // Never saved, so not in the JSON: carry it over.
            next.notch.border_effect.preview = cfg.notch.border_effect.preview;
            *cfg = next;
            true
        }
        Err(_) => false,
    }
}
