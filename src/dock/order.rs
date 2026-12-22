//! Keep Windows pin membership live, but store only the user's Venu order.
use super::{AppConfig, Config, Dock, Item, Layout, RwLock, POINT};

fn pinned(item: &Item) -> bool {
    item.system || item.pin.is_some()
}

fn running(item: &Item) -> bool {
    !pinned(item) && !item.is_start() && !item.divider()
}

pub(super) fn can_move(items: &[Item], i: usize, j: usize) -> bool {
    let (Some(a), Some(b)) = (items.get(i), items.get(j)) else {
        return false;
    };
    (pinned(a) && pinned(b)) || (running(a) && running(b))
}

pub(super) fn moved(a: POINT, b: POINT) -> bool {
    (a.x - b.x).abs() > 6 || (a.y - b.y).abs() > 6
}

impl Config {
    fn slot(&self, pin: usize) -> Option<usize> {
        self.mirrored_slots
            .iter()
            .enumerate()
            .filter(|(_, p)| p.is_none())
            .nth(pin)
            .map(|(i, _)| i)
    }

    pub(crate) fn remove_pin(&mut self, pin: usize) {
        if let Some(i) = self.slot(pin) {
            self.mirrored_slots.remove(i);
        }
        self.pins.remove(pin);
    }

    pub(super) fn insert_separator(&mut self, after: Option<usize>) {
        if let Some(i) = after.and_then(|pin| self.slot(pin)) {
            self.mirrored_slots.insert(i + 1, None);
        }
        self.pins
            .insert(after.map_or(self.pins.len(), |i| i + 1), None);
    }

    fn remember(&mut self, items: &mut [Item]) {
        self.pins.clear();
        self.mirrored_slots.clear();
        for item in items {
            if item.system {
                self.mirrored_slots.push(Some(item.path.clone()));
            } else if item.pin.is_some() {
                item.pin = Some(self.pins.len());
                self.pins.push((!item.divider()).then(|| item.path.clone()));
                self.mirrored_slots.push(None);
            }
        }
        if self.mirrored_slots.len() == self.pins.len() {
            self.mirrored_slots.clear();
        }
    }
}

pub(super) fn arrange(items: &mut Vec<Item>, slots: &[Option<String>], session: &mut Vec<String>) {
    // Worker order is Start, local pins, mirrored pins, optional divider, running.
    if !slots.is_empty() && items.first().is_some_and(Item::is_start) {
        let count = items.iter().skip(1).take_while(|it| pinned(it)).count();
        let mut pins: Vec<_> = items.drain(1..1 + count).collect();
        let mut ordered = Vec::with_capacity(count);
        for slot in slots {
            let index = pins.iter().position(|it| match slot {
                Some(path) => it.system && path.eq_ignore_ascii_case(&it.path),
                None => !it.system,
            });
            if let Some(i) = index {
                ordered.push(pins.remove(i));
            }
        }
        ordered.extend(pins);
        // A trailing manual separator can double as the section boundary.
        let needs_divider =
            ordered.last().is_some_and(|it| !it.divider()) && items.iter().any(running);
        if items.get(1).is_some_and(Item::divider) {
            items.remove(1);
        }
        if needs_divider {
            ordered.push(Item {
                path: String::new(),
                name: String::new(),
                target: String::new(),
                ..Item::start()
            });
        }
        items.splice(1..1, ordered);
    }
    if !session.is_empty() {
        let start = items.iter().position(running).unwrap_or(items.len());
        let apps = &mut items[start..];
        apps.sort_by_key(|it| {
            session
                .iter()
                .position(|p| *p == it.path)
                .unwrap_or(usize::MAX)
        });
        *session = apps.iter().map(|it| it.path.clone()).collect();
    }
}

impl Dock {
    pub(super) fn reorder(&mut self, shared: &RwLock<AppConfig>, from: usize, to: usize) {
        if self.cfg.locked || from == to || !can_move(&self.items, from, to) {
            return;
        }
        let mut cfg = shared.write();
        if cfg.dock.locked
            || cfg.dock.pins != self.applied
            || cfg.dock.mirrored_slots != self.cfg.mirrored_slots
        {
            return;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        let lift = self.lifts.remove(from);
        self.lifts.insert(to, lift);
        if pinned(&self.items[to]) {
            cfg.dock.remember(&mut self.items);
            self.applied.clone_from(&cfg.dock.pins);
            self.cfg.pins.clone_from(&cfg.dock.pins);
            self.cfg.mirrored_slots.clone_from(&cfg.dock.mirrored_slots);
            super::save_dock(&cfg);
            self.refresh = None;
        } else {
            self.running_order = self
                .items
                .iter()
                .filter(|it| running(it))
                .map(|it| it.path.clone())
                .collect();
        }
        self.layer.invalidate();
        super::stage::publish(&self.items, self.icons);
        self.selected = None;
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Item> {
        let mut items = vec![Item::start()];
        for (path, pin, system) in [
            ("A", Some(0), false),
            ("", Some(1), false),
            ("B", None, true),
            ("", None, false),
            ("C", None, false),
            ("D", None, false),
        ] {
            items.push(Item {
                path: path.into(),
                pin,
                system,
                ..Item::start()
            });
        }
        items
    }

    #[test]
    fn local_order_keeps_live_membership_and_session_only_running_order() {
        let mut cfg: Config = serde_json::from_str("{}").unwrap();
        assert!(cfg.locked);
        cfg.locked = false;
        let mut items = sample();
        assert!(can_move(&items, 1, 3) && can_move(&items, 2, 3) && can_move(&items, 5, 6));
        assert!(!can_move(&items, 0, 3) && !can_move(&items, 2, 4) && !can_move(&items, 3, 5));
        items.swap(1, 3);
        cfg.remember(&mut items);
        assert_eq!(cfg.pins, [None, Some("A".into())]);
        let saved: Config = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(cfg, saved);
        let mut fresh = sample();
        fresh.swap(1, 2);
        let mut session = vec!["D".to_owned(), "C".to_owned()];
        arrange(&mut fresh, &saved.mirrored_slots, &mut session);
        let paths = |v: &[Item]| v.iter().map(|it| it.path.clone()).collect::<Vec<_>>();
        assert_eq!(paths(&fresh), ["venu:start", "B", "", "A", "", "D", "C"]);
        fresh.remove(1);
        fresh.remove(4);
        fresh.insert(
            3,
            Item {
                path: "E".into(),
                system: true,
                ..Item::start()
            },
        );
        arrange(&mut fresh, &saved.mirrored_slots, &mut session);
        assert_eq!(paths(&fresh), ["venu:start", "", "A", "E", "", "C"]);
        assert_eq!(session, ["C"]);
        cfg.remove_pin(0);
        assert_eq!(cfg.mirrored_slots, [Some("B".into()), None]);
    }

    #[test]
    fn drag_preserves_hit_boxes_and_reverses_without_lifting_in_reduced_motion() {
        let items = sample();
        let area = windows::Win32::Foundation::RECT {
            right: 1920,
            bottom: 1080,
            ..Default::default()
        };
        let base = Layout::new(&items, area, 48., 1., Default::default(), &[], 12);
        let mut drag = Drag::default();
        let mut frame = base.clone();
        drag.position(&mut frame, 1, 3, 42, Some(1. / 120.));
        assert!(frame.rects[1].top < base.rects[1].top);
        assert!(frame.rects[2].left < base.rects[2].left);
        let mut reversed = base.clone();
        drag.position(&mut reversed, 1, 1, 0, None);
        assert_eq!(reversed.rects, base.rects);
        assert!(!moved(POINT::default(), POINT { x: 6, y: 0 }));
        assert!(moved(POINT::default(), POINT { x: 7, y: 0 }));
    }
}

#[derive(Default)]
pub(super) struct Drag {
    shifts: Vec<f32>,
    pub(super) settled: bool,
}

impl Drag {
    // Keep the original hit boxes still. Only the drawn positions change.
    pub(super) fn position(
        &mut self,
        frame: &mut Layout,
        from: usize,
        to: usize,
        dx: i32,
        dt: Option<f32>,
    ) {
        frame.dragging = Some(from);
        self.shifts.resize(frame.rects.len(), 0.);
        let gap = frame.rects[0].left - frame.plate.left;
        let width = frame.rects[from].right - frame.rects[from].left + gap;
        let step = dt.map_or(1., |t| 1. - (-t * 32.).exp());
        self.settled = true;
        for (i, r) in frame.rects.iter_mut().enumerate() {
            let shift = if i == from {
                let lift = if dt.is_some() {
                    (6. * frame.scale).min(r.top)
                } else {
                    0.
                };
                r.top -= lift;
                r.bottom -= lift;
                (dx as f32)
                    .max(frame.plate.left - r.left)
                    .min(frame.plate.right - r.right)
            } else {
                let target = if from < i && i <= to {
                    -width
                } else if to <= i && i < from {
                    width
                } else {
                    0.
                };
                self.shifts[i] += (target - self.shifts[i]) * step;
                if (target - self.shifts[i]).abs() < 0.01 {
                    self.shifts[i] = target;
                } else {
                    self.settled = false;
                }
                self.shifts[i]
            };
            r.left += shift;
            r.right += shift;
        }
    }
}
