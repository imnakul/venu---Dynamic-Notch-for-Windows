//! Match changes in the active window to a Dock slot. No window images live here.
use super::{apps, Dock, Item, Layout};
use std::{cell::RefCell, collections::HashSet, time::Instant};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

// The Shelf and Dock dispatch opens on the overlay thread, before ShellExecute.
thread_local! { static OPEN: RefCell<Option<String>> = const {RefCell::new(None)}; }
pub(super) fn discard_open() {
    OPEN.with(|slot| slot.take());
}
pub(crate) fn note_open(path: &str) {
    OPEN.with(|slot| slot.replace(Some(path.to_owned())));
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    Icon(RECT),
}

struct Launch {
    path: String,
    target: String,
    previous: HashSet<isize>,
    started: Instant,
    checked: Option<(HWND, Instant)>,
}
impl Launch {
    unsafe fn matches(&mut self, front: HWND) -> bool {
        if self.previous.contains(&(front.0 as isize))
            || self
                .checked
                .is_some_and(|(h, t)| h == front && t.elapsed().as_millis() < 120)
        {
            return false;
        }
        self.checked = Some((front, Instant::now()));
        // Ignore splash screens, prompts and tool windows while the app starts.
        let style = GetWindowLongW(front, GWL_STYLE) as u32;
        if style & (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_MINIMIZEBOX.0) == 0 {
            return false;
        }
        apps::app_path(front).is_some_and(|(exe, id)| {
            exe.eq_ignore_ascii_case(&self.target)
                || id.is_some_and(|id| id.eq_ignore_ascii_case(&self.target))
        })
    }
}

#[derive(Default)]
pub struct Watch {
    last: Option<(HWND, RECT)>,
    minimized: HashSet<isize>,
    launches: Vec<Launch>,
}

impl Watch {
    // Seed windows already minimized when Venu starts. Refresh on the ordinary
    // roster cadence, not on each frame. A foreground minimize is also recorded below.
    pub unsafe fn sync(&mut self, items: &[Item]) {
        self.minimized.clear();
        self.minimized.extend(
            items
                .iter()
                .flat_map(|i| i.windows.iter().copied())
                .filter(|&id| IsIconic(HWND(id as _)).as_bool()),
        );
    }

    pub unsafe fn poll(
        &mut self,
        enabled: bool,
        front: HWND,
        items: &[Item],
        layout: Option<&Layout>,
        pointer_action: bool,
    ) -> Option<(HWND, Origin)> {
        let open = OPEN.with(|slot| slot.take());
        if !enabled {
            self.last = None;
            self.launches.clear();
            self.minimized.clear();
            return None;
        }
        if let Some(path) = open {
            if let Some(item) = items.iter().find(|i| {
                i.path.eq_ignore_ascii_case(&path) || i.target.eq_ignore_ascii_case(&path)
            }) {
                self.launches.retain(|l| l.path != item.path);
                if self.launches.len() >= 4 {
                    self.launches.remove(0);
                }
                self.launches.push(Launch {
                    path: item.path.clone(),
                    target: item.target.clone(),
                    previous: items
                        .iter()
                        .flat_map(|i| i.windows.iter().copied())
                        .collect(),
                    started: Instant::now(),
                    checked: None,
                });
            }
        }
        self.launches.retain(|l| l.started.elapsed().as_secs() < 15);
        if let Some((old, _)) = self.last {
            if old != front && IsIconic(old).as_bool() {
                self.minimized.insert(old.0 as isize);
            }
        }
        let mut rect = RECT::default();
        if IsIconic(front).as_bool() {
            self.minimized.insert(front.0 as isize);
            self.last = None;
            return None;
        }
        if front.is_invalid()
            || GetWindowRect(front, &mut rect).is_err()
            || rect.right <= rect.left
            || rect.bottom <= rect.top
        {
            self.last = None;
            return None;
        }
        // Maximize and restore are not animated: Windows has already
        // snapped the window by the time it can be seen here, so any
        // overlay drawn now would replay the change a moment later.
        self.last = Some((front, rect));
        let layout = layout?;
        let id = front.0 as isize;
        if self.minimized.remove(&id) && pointer_action {
            let i = items.iter().position(|item| item.windows.contains(&id))?;
            return Some((front, Origin::Icon(Dock::icon_rect(layout, i))));
        }
        if let Some(index) = self.launches.iter_mut().position(|l| l.matches(front)) {
            let launch = self.launches.remove(index);
            let i = items.iter().position(|item| item.path == launch.path)?;
            return Some((front, Origin::Icon(Dock::icon_rect(layout, i))));
        }
        None
    }
}
