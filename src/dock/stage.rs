//! Read-only Settings previews. No desktop HWNDs, shell commands or capture.
use super::{render, status, Item, Layer, Layout, Styled};
use parking_lot::RwLock;
use std::sync::Arc;
use windows::{
    core::Result,
    Win32::Foundation::{POINT, RECT, SIZE},
};

pub(crate) use super::center::Sample as Center;
type Snapshot = (Vec<Item>, status::Indicators);
static ITEMS: RwLock<Option<Arc<Snapshot>>> = RwLock::new(None);

// Reuse already resolved icons. Never ask Explorer or enumerate windows on the UI thread.
pub(super) fn publish(items: &[Item], indicators: status::Indicators) {
    let mut slot = ITEMS.write();
    if items.is_empty() {
        *slot = None;
    } else if slot.as_ref().is_none_or(|old| {
        old.1 != indicators
            || old.0.len() != items.len()
            || !items.iter().zip(&old.0).all(|(a, b)| a.same(b))
    }) {
        *slot = Some(Arc::new((items.to_vec(), indicators)));
    }
}

pub(crate) struct Picture {
    pub at: POINT,
    pub size: SIZE,
    pub glass: [f32; 4],
    pub radius: f32,
    pub rgba: Vec<u8>,
}

impl Picture {
    pub(super) fn read(layer: &Layer, at: POINT, size: SIZE, glass: [f32; 4], radius: f32) -> Self {
        let mut rgba = Vec::new();
        layer
            .surface
            .read_rgba(size.cx as u32, size.cy as u32, &mut rgba);
        Self {
            at,
            size,
            glass,
            radius,
            rgba,
        }
    }
}

pub(crate) struct Dock {
    layer: Layer,
    clock: Layer,
    snapshot: Arc<Snapshot>,
    lifts: Vec<f32>,
    last: Option<(Styled, RECT, f32, Option<usize>, status::View)>,
    layout: Option<Layout>,
}
impl Dock {
    pub fn new() -> Result<Self> {
        Ok(Self {
            layer: unsafe { Layer::offscreen()? },
            clock: unsafe { Layer::offscreen()? },
            snapshot: Arc::new((vec![Item::start()], Default::default())),
            lifts: vec![0.],
            last: None,
            layout: None,
        })
    }

    pub fn draw(
        &mut self,
        cfg: &crate::config::AppConfig,
        size: SIZE,
        scale: f32,
        pointer: Option<POINT>,
        dt: f32,
        reduced: bool,
    ) -> Result<(Option<Vec<Picture>>, bool)> {
        if let Some(next) = ITEMS
            .read()
            .clone()
            .filter(|s| !Arc::ptr_eq(s, &self.snapshot))
        {
            self.snapshot = next;
            self.layer.invalidate();
            self.lifts = vec![0.; self.snapshot.0.len()];
            self.layout = None;
            self.last = None;
        }
        let d = &cfg.dock;
        let (items, icons) = &*self.snapshot;
        let base = d.size.clamp(32, 72) as f32;
        let scale = scale.min(size.cy as f32 / (base * 2.2 + 42. + d.bottom_gap as f32));
        let area = RECT {
            right: size.cx,
            bottom: size.cy - (scale * d.bottom_gap as f32).round() as i32,
            ..Default::default()
        };
        let mut view = status::View::new(area, scale, d, *icons, cfg.notch.clock_24h);
        view.flush = d.bottom_gap == 0;
        let slots = if d.tray {
            view.fit(area, scale, d, items)
        } else {
            area
        };
        let layout =
            |lifts: &[f32]| Layout::new(items, slots, base, scale, d.spacing, lifts, d.padding);
        let resting = layout(&[]);
        let hit = pointer.filter(|&p| self.layout.as_ref().unwrap_or(&resting).hit(p).is_some());
        let (changed, moving) = resting.advance_lifts(
            items,
            &mut self.lifts,
            hit.map(|p| (p.x - resting.at.x) as f32),
            dt,
            reduced,
        );
        let l = layout(&self.lifts);
        let selected = hit.and_then(|p| l.hit(p));
        let same_panel = self
            .last
            .as_ref()
            .is_some_and(|(prev, bounds, dpi, _, clock)| {
                prev.matches(cfg) && *bounds == area && *dpi == scale && *clock == view
            });
        if !changed && same_panel && self.last.as_ref().is_some_and(|last| last.3 == selected) {
            return Ok((None, moving));
        }
        self.layer.flush = view.flush;
        let styled = Styled::from(cfg);
        unsafe {
            self.layer.draw(&l, items, &styled, selected, None)?;
        }
        let r = l.plate;
        let mut result = vec![Picture::read(
            &self.layer,
            l.at,
            l.size,
            [r.left, r.top, r.right, r.bottom],
            render::radius(r.bottom - r.top, d.roundness),
        )];
        if d.tray && !same_panel {
            unsafe {
                status::Panel::draw(&mut self.clock, &view, &styled)?;
            }
            let h = view.size.cy as f32 - 2.;
            result.push(Picture::read(
                &self.clock,
                view.at,
                view.size,
                [1., 1., view.size.cx as f32 - 1., h + 1.],
                render::radius(h, d.roundness),
            ));
        }
        self.layout = Some(l);
        if let Some(last) = self.last.as_mut().filter(|_| same_panel) {
            last.3 = selected;
        } else {
            self.last = Some((styled, area, scale, selected, view));
        }
        Ok((Some(result), moving))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;

    #[test]
    fn dock_hover_uses_the_visible_icon_and_reduced_motion_resets_it() -> Result<()> {
        let mut cfg = AppConfig::default();
        cfg.dock.tray = true;
        let mut dock = Dock::new()?;
        let area = SIZE { cx: 720, cy: 172 };
        let (first, moving) = dock.draw(&cfg, area, 1., None, 0.01, false)?;
        let first = first.unwrap();
        assert!(!moving);
        assert_eq!(first.len(), 2);
        assert!(first
            .iter()
            .all(|pic| pic.rgba.chunks_exact(4).any(|v| v[3] > 128)));
        let l = dock.layout.as_ref().unwrap();
        let r = l.rects[0];
        let hover = Some(POINT {
            x: l.at.x + ((r.left + r.right) / 2.) as i32,
            y: l.at.y + ((r.top + r.bottom) / 2.) as i32,
        });
        let (frame, moving) = dock.draw(&cfg, area, 1., hover, 0.01, false)?;
        assert!(moving && dock.lifts[0] > 0.);
        assert_ne!(first[0].rgba, frame.unwrap()[0].rgba);
        assert!(!dock.draw(&cfg, area, 1., hover, 0.01, true)?.1);
        assert_eq!(dock.lifts[0], 0.);
        cfg.dock.tray = false;
        assert_eq!(
            dock.draw(&cfg, area, 1., None, 0.01, true)?
                .0
                .unwrap()
                .len(),
            1
        );
        Ok(())
    }

    #[test]
    fn drawer_maps_only_scaled_tab_hits() -> Result<()> {
        let cfg = AppConfig::default();
        let mut drawer = Center::new()?;
        for area in [SIZE { cx: 360, cy: 210 }, SIZE { cx: 960, cy: 720 }] {
            for tab in 0..3 {
                let pic = drawer.draw(&cfg, area, 1.25, tab, tab as f32)?.unwrap();
                let scale = pic.size.cx as f32 / 380.;
                let hit = |x: f32, y: f32| {
                    drawer.tab_at(POINT {
                        x: pic.at.x + (x * scale) as i32,
                        y: pic.at.y + (y * scale) as i32,
                    })
                };
                assert_eq!(hit(80. + 110. * tab as f32, 79.), Some(tab));
                assert_eq!(hit(95., 146.), None);
                assert!(pic.rgba.chunks_exact(4).any(|v| v[3] > 128));
                assert!(pic.size.cy <= area.cy && pic.size.cx <= area.cx);
            }
        }
        Ok(())
    }
}
