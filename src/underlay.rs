//! Glass that Windows draws, so Venu shows up in screenshots and recordings.
//!
//! Venu's surfaces are layered windows, which cannot blur what is behind them.
//! Each one gets a second, click-through window directly underneath, holding
//! nothing but Windows' own live blur cut to the shape of the glass. The
//! layered window keeps the tint, text and input exactly as before.
//!
//! Nothing here reads the screen, so no window has to hide from capture. Where
//! Windows cannot do this (before Windows 11), [`available`] is false and the
//! callers keep the older sampled blur in [`crate::notch::backdrop`].
//!
//! Everything lives on the overlay thread, the only one that calls [`init`].

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::{
    core::{implement, w, Interface, Result},
    Foundation::Numerics::{Matrix3x2, Vector2, Vector3},
    Graphics::{IGeometrySource2D, IGeometrySource2D_Impl},
    System::DispatcherQueueController,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH},
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
            WinRT::{
                Composition::ICompositorDesktopInterop,
                CreateDispatcherQueueController, DispatcherQueueOptions,
                Graphics::Direct2D::{IGeometrySource2DInterop, IGeometrySource2DInterop_Impl},
                DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            },
        },
        UI::WindowsAndMessaging::*,
    },
    UI::{
        Color,
        Composition::{
            CompositionBrush, CompositionPath, Compositor, ContainerVisual,
            Desktop::DesktopWindowTarget, SpriteVisual,
        },
    },
};

/// Transparency and energy saver are looked at this often.
const POLICY_REFRESH: Duration = Duration::from_secs(1);

/// What stands in for the blur while Windows has transparency turned off.
const SOLID: Color = Color {
    A: 255,
    R: 30,
    G: 32,
    B: 40,
};

/// One piece of glass, in the pixels of the window it belongs to.
pub struct Shape {
    pub geometry: ID2D1Geometry,
    pub opacity: f32,
}

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source(ID2D1Geometry);
impl IGeometrySource2D_Impl for Source_Impl {}
impl IGeometrySource2DInterop_Impl for Source_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Option<&ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

struct Shared {
    compositor: Compositor,
    blur: CompositionBrush,
    solid: CompositionBrush,
    use_blur: Cell<bool>,
    read_at: Cell<Instant>,
    windows: RefCell<Vec<Weak<RefCell<Vec<SpriteVisual>>>>>,
    _queue: DispatcherQueueController,
}

impl Shared {
    fn brush(&self) -> &CompositionBrush {
        if self.use_blur.get() {
            &self.blur
        } else {
            &self.solid
        }
    }
}

thread_local! {
    // Leaked on purpose: composition objects must not be torn down while
    // Windows is unwinding the thread.
    static SHARED: Cell<Option<&'static Shared>> = const { Cell::new(None) };
}

/// The same answer for the Settings thread.
static SUPPORTED: AtomicBool = AtomicBool::new(false);

/// Whether the overlay thread is using Windows' glass.
pub fn supported() -> bool {
    SUPPORTED.load(Ordering::Relaxed)
}

/// Set this thread up to draw glass. Its message loop must keep running.
pub fn init() -> bool {
    if available() {
        return true;
    }
    let made = unsafe { connect() };
    if let Err(e) = &made {
        eprintln!("[glass] Windows glass unavailable, using the sampled blur: {e:?}");
    }
    made.is_ok()
}

unsafe fn connect() -> Result<()> {
    let queue = CreateDispatcherQueueController(DispatcherQueueOptions {
        dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
        threadType: DQTYPE_THREAD_CURRENT,
        apartmentType: DQTAT_COM_STA,
    })?;
    let compositor = Compositor::new()?;
    let shared: &'static Shared = Box::leak(Box::new(Shared {
        blur: compositor.CreateHostBackdropBrush()?.cast()?,
        solid: compositor.CreateColorBrushWithColor(SOLID)?.cast()?,
        compositor,
        use_blur: Cell::new(windows_draws_blur()),
        read_at: Cell::new(Instant::now()),
        windows: RefCell::default(),
        _queue: queue,
    }));
    // The backdrop attribute only exists on Windows 11, so making one window
    // is the check.
    Underlay::with(shared)?;
    SHARED.set(Some(shared));
    SUPPORTED.store(true, Ordering::Relaxed);
    Ok(())
}

/// Whether this thread can put Windows' glass under a window.
pub fn available() -> bool {
    SHARED.get().is_some()
}

/// Follow the Transparency effects and energy saver settings.
pub fn tick() {
    let Some(shared) = SHARED.get() else { return };
    if shared.read_at.get().elapsed() < POLICY_REFRESH {
        return;
    }
    shared.read_at.set(Instant::now());
    use_blur(shared, windows_draws_blur());
}

fn use_blur(shared: &Shared, blur: bool) {
    if shared.use_blur.replace(blur) == blur {
        return;
    }
    shared.windows.borrow_mut().retain(|w| {
        let Some(sprites) = w.upgrade() else {
            return false;
        };
        for sprite in sprites.borrow().iter() {
            let _ = sprite.SetBrush(shared.brush());
        }
        true
    });
}

fn windows_draws_blur() -> bool {
    let mut on = 1u32;
    let mut size = 4u32;
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe {
        // A missing value means the default, which is on.
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut on as *mut u32).cast()),
            Some(&mut size),
        );
        let _ = GetSystemPowerStatus(&mut power);
    }
    blur_allowed(on != 0, power.SystemStatusFlag == 1)
}

fn blur_allowed(transparency: bool, energy_saver: bool) -> bool {
    transparency && !energy_saver
}

pub(crate) unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

/// The blur window under one of Venu's surfaces.
pub struct Underlay {
    hwnd: HWND,
    shared: &'static Shared,
    target: DesktopWindowTarget,
    root: ContainerVisual,
    sprites: Rc<RefCell<Vec<SpriteVisual>>>,
    shown: bool,
}

impl Drop for Underlay {
    fn drop(&mut self) {
        unsafe {
            let _ = self.target.SetRoot(None);
            let _ = self.target.Close();
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

impl Underlay {
    /// `None` when Windows cannot do it; use the sampled blur instead.
    pub fn new() -> Option<Self> {
        let shared = SHARED.get()?;
        unsafe { Self::with(shared) }
            .map_err(|e| eprintln!("[glass] could not create a glass window: {e:?}"))
            .ok()
    }

    unsafe fn with(shared: &'static Shared) -> Result<Self> {
        let instance = GetModuleHandleW(None)?;
        let name = w!("VenuGlass");
        let _ = RegisterClassW(&WNDCLASSW {
            hInstance: instance.into(),
            lpszClassName: name,
            lpfnWndProc: Some(proc),
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT,
            name,
            w!("Venu glass"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            instance,
            None,
        )?;
        let build = || -> Result<(DesktopWindowTarget, ContainerVisual)> {
            // Once, before the window has any content.
            let on = BOOL::from(true);
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_HOSTBACKDROPBRUSH,
                (&on as *const BOOL).cast(),
                std::mem::size_of::<BOOL>() as u32,
            )?;
            let target = shared
                .compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(hwnd, true)?;
            let root = shared.compositor.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            Ok((target, root))
        };
        let (target, root) = match build() {
            Ok(built) => built,
            Err(e) => {
                let _ = DestroyWindow(hwnd);
                return Err(e);
            }
        };
        let sprites = Rc::new(RefCell::new(Vec::new()));
        let mut windows = shared.windows.borrow_mut();
        windows.retain(|w| w.strong_count() > 0);
        windows.push(Rc::downgrade(&sprites));
        Ok(Self {
            hwnd,
            shared,
            target,
            root,
            sprites,
            shown: false,
        })
    }

    /// Match `content`, which now covers `size` pixels at `at`. `offset` is
    /// the point of the shapes' own space that lands on its top-left corner.
    pub fn update(
        &mut self,
        content: HWND,
        at: POINT,
        size: SIZE,
        offset: POINT,
        shapes: &[Shape],
        opacity: f32,
    ) {
        if shapes.is_empty() || opacity <= 0.0 {
            return self.hide();
        }
        if let Err(e) = self.arrange(size, offset, shapes, opacity) {
            eprintln!("[glass] could not update: {e:?}");
            return self.hide();
        }
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                at.x,
                at.y,
                size.cx,
                size.cy,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
        self.place(content);
        if !self.shown {
            self.shown = true;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
        }
    }

    fn arrange(&self, size: SIZE, offset: POINT, shapes: &[Shape], opacity: f32) -> Result<()> {
        let c = &self.shared.compositor;
        let mut sprites = self.sprites.borrow_mut();
        while sprites.len() < shapes.len() {
            let sprite = c.CreateSpriteVisual()?;
            sprite.SetBrush(self.shared.brush())?;
            self.root.Children()?.InsertAtTop(&sprite)?;
            sprites.push(sprite);
        }
        self.root.SetOpacity(opacity.clamp(0.0, 1.0))?;
        self.root.SetOffset(Vector3 {
            X: -offset.x as f32,
            Y: -offset.y as f32,
            Z: 0.0,
        })?;
        for (i, sprite) in sprites.iter().enumerate() {
            let Some(shape) = shapes.get(i) else {
                sprite.SetIsVisible(false)?;
                continue;
            };
            let source: IGeometrySource2D = Source(shape.geometry.clone()).into();
            let path = c.CreatePathGeometryWithPath(&CompositionPath::Create(&source)?)?;
            sprite.SetClip(&c.CreateGeometricClipWithGeometry(&path)?)?;
            sprite.SetSize(Vector2 {
                X: (offset.x + size.cx) as f32,
                Y: (offset.y + size.cy) as f32,
            })?;
            sprite.SetOpacity(shape.opacity.clamp(0.0, 1.0))?;
            sprite.SetIsVisible(true)?;
        }
        Ok(())
    }

    /// Sit directly under `content`, after anything that may have raised it.
    pub fn place(&self, content: HWND) {
        unsafe {
            let mut next = GetWindow(content, GW_HWNDNEXT).unwrap_or_default();
            // Hidden helper windows between the two do not matter.
            for _ in 0..8 {
                if next.is_invalid() || next == self.hwnd || IsWindowVisible(next).as_bool() {
                    break;
                }
                next = GetWindow(next, GW_HWNDNEXT).unwrap_or_default();
            }
            if next == self.hwnd {
                return;
            }
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            let topmost =
                |h| GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == WS_EX_TOPMOST.0;
            if topmost(content) != topmost(self.hwnd) {
                let band = if topmost(content) {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                };
                let _ = SetWindowPos(self.hwnd, band, 0, 0, 0, 0, flags);
            }
            let _ = SetWindowPos(self.hwnd, content, 0, 0, 0, 0, flags);
        }
    }

    pub fn move_to(&self, at: POINT) {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                at.x,
                at.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }

    pub fn hide(&mut self) {
        if std::mem::take(&mut self.shown) {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    /// The window, while it is on screen.
    pub fn hwnd(&self) -> Option<HWND> {
        self.shown.then_some(self.hwnd)
    }
}

/// `geometry` as `t` would draw it now, in window pixels.
pub fn placed(t: &ID2D1RenderTarget, geometry: &ID2D1Geometry) -> Result<ID2D1Geometry> {
    unsafe {
        let mut now = Matrix3x2::default();
        t.GetTransform(&mut now);
        t.GetFactory()?
            .CreateTransformedGeometry(geometry, &now)?
            .cast()
    }
}

/// Take away what is already drawn inside `geometry` (window pixels), so the
/// shadow of a card, or whatever it covers, does not lie on top of its glass.
pub fn punch(t: &ID2D1RenderTarget, geometry: &ID2D1Geometry, amount: f32) -> Result<()> {
    if amount <= 0.0 {
        return Ok(());
    }
    unsafe {
        let mut before = Matrix3x2::default();
        t.GetTransform(&mut before);
        t.SetTransform(&Matrix3x2::identity());
        let result = cut(t, geometry, amount);
        t.SetTransform(&before);
        result
    }
}

unsafe fn cut(t: &ID2D1RenderTarget, geometry: &ID2D1Geometry, amount: f32) -> Result<()> {
    let dc: ID2D1DeviceContext = t.cast()?;
    let clear = D2D1_COLOR_F::default();
    if amount >= 1.0 {
        let brush = t.CreateSolidColorBrush(&clear, None)?;
        dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
        t.FillGeometry(geometry, &brush, None);
        dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
        return Ok(());
    }
    // A card that is still fading in only takes away its own share.
    let mask = t.CreateCompatibleRenderTarget(
        None,
        None,
        None,
        D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
    )?;
    let ink = D2D1_COLOR_F { a: amount, ..clear };
    mask.BeginDraw();
    mask.Clear(Some(&clear));
    mask.FillGeometry(geometry, &mask.CreateSolidColorBrush(&ink, None)?, None);
    mask.EndDraw(None, None)?;
    dc.DrawImage(
        &mask.GetBitmap()?,
        None,
        None,
        D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
        D2D1_COMPOSITE_MODE_DESTINATION_OUT,
    );
    Ok(())
}

/// On-screen checks: hard stripes go behind the glass, and a plain screen
/// capture has to show them blurred.
#[cfg(test)]
pub mod probe {
    use super::*;
    use windows::Win32::Graphics::Gdi::*;

    pub struct Stripes(HWND);
    impl Drop for Stripes {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    unsafe extern "system" fn paint(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg != WM_PAINT {
            return DefWindowProcW(hwnd, msg, w, l);
        }
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut r = RECT::default();
        let _ = GetClientRect(hwnd, &mut r);
        for x in (0..r.right).step_by(4) {
            let bar = RECT {
                left: x,
                right: x + 4,
                ..r
            };
            let ink = if x % 8 == 0 { WHITE_BRUSH } else { BLACK_BRUSH };
            FillRect(dc, &bar, HBRUSH(GetStockObject(ink).0));
        }
        let _ = EndPaint(hwnd, &ps);
        LRESULT(0)
    }

    pub fn start() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
        }
        assert!(init(), "Windows glass is not available here");
        assert!(windows_draws_blur(), "transparency effects are off");
    }

    /// Behave as if Transparency effects were switched on or off.
    pub fn transparency(on: bool) {
        use_blur(SHARED.get().unwrap(), on);
    }

    pub fn stripes(x: i32, y: i32, w: i32, h: i32) -> Stripes {
        unsafe {
            let instance = GetModuleHandleW(None).unwrap();
            let name = w!("VenuStripes");
            RegisterClassW(&WNDCLASSW {
                hInstance: instance.into(),
                lpszClassName: name,
                lpfnWndProc: Some(paint),
                ..Default::default()
            });
            let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let style = WS_POPUP | WS_VISIBLE;
            Stripes(
                CreateWindowExW(
                    ex, name, name, style, x, y, w, h, None, None, instance, None,
                )
                .unwrap(),
            )
        }
    }

    pub fn pump(ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    /// What a screenshot tool gets: brightness of `w` pixels along a row.
    pub fn row(x: i32, y: i32, w: i32) -> Vec<i32> {
        area(x, y, w, 1)
    }

    /// The same for `h` rows at one moment, top to bottom.
    pub fn area(x: i32, y: i32, w: i32, h: i32) -> Vec<i32> {
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(dc, bitmap);
            BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT).unwrap();
            let area = (0..w * h)
                .map(|i| {
                    let c = GetPixel(dc, i % w, i / w).0;
                    ((c & 255) + (c >> 8 & 255) + (c >> 16 & 255)) as i32 / 3
                })
                .collect();
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap);
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            area
        }
    }

    /// Keep a picture of the test's own part of the screen in the temp folder.
    pub fn save(name: &str, x: i32, y: i32, w: i32, h: i32) {
        let pixels: Vec<u8> = area(x, y, w, h).into_iter().map(|v| v as u8).collect();
        let file = std::env::temp_dir().join(format!("venu-glass-{name}.png"));
        image::save_buffer(file, &pixels, w as u32, h as u32, image::ColorType::L8).unwrap();
    }

    /// Brightest minus darkest: 255 for bare stripes, near 0 when blurred.
    pub fn contrast(row: &[i32]) -> i32 {
        row.iter().max().unwrap() - row.iter().min().unwrap()
    }

    pub fn visible_to_capture(hwnd: HWND) -> bool {
        let mut affinity = 1;
        unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity) }.unwrap();
        affinity == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_follows_transparency_and_energy_saver() {
        assert!(blur_allowed(true, false));
        assert!(!blur_allowed(false, false));
        assert!(!blur_allowed(true, true));
    }

    #[test]
    fn without_a_glass_thread_the_sampled_blur_stays() {
        std::thread::spawn(|| {
            assert!(!available());
            assert!(Underlay::new().is_none());
        })
        .join()
        .unwrap();
    }
}
