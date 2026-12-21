//! Battery display docked into the taskbar, next to the task buttons, as a layered child window
//! of the taskbar's band. Runs its own thread with a message loop; recreates itself when Explorer
//! restarts.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use apd_core::taskbar::{self, Rect};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GetDC, MapWindowPoints,
    ReleaseDC, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_BOLD, FW_NORMAL, HBITMAP, HDC, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowExW, FindWindowW, GetMessageW,
    GetParent, GetWindowLongPtrW, GetWindowRect, IsWindow, KillTimer, MoveWindow, PostMessageW, PostQuitMessage,
    RegisterClassW, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow,
    CREATESTRUCTW, GWLP_USERDATA, HWND_TOP, MSG, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WM_APP, WM_CLOSE,
    WM_DESTROY, WM_LBUTTONUP, WM_NCCREATE, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED,
    WS_EX_NOACTIVATE,
};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Text,
    Icon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PodLevel {
    pub level: u8,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Content {
    pub style: Style,
    pub left: Option<PodLevel>,
    pub right: Option<PodLevel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Left,
    Right,
}

type ClickHandler = Box<dyn Fn(Click) + Send + Sync>;

struct Shared {
    content: Mutex<Option<Content>>,
    hwnd: AtomicIsize,
    closing: AtomicBool,
    /// The task buttons were shrunk to make room and must be restored.
    shrunk: AtomicBool,
    on_click: ClickHandler,
}

const WM_APP_UPDATE: u32 = WM_APP + 1;
const TIMER_ID: usize = 1;
const CHECK_INTERVAL_MS: u32 = 2000;
const REATTACH_DELAY: Duration = Duration::from_secs(2);
const LOW_BATTERY: u8 = 20;

/// Windows 11 draws the task buttons itself; moving `MSTaskSwWClass` has no effect there.
fn is_windows_11() -> bool {
    static RESULT: OnceLock<bool> = OnceLock::new();
    *RESULT.get_or_init(|| {
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
            .and_then(|key| key.get_value::<String, _>("CurrentBuildNumber"))
            .ok()
            .and_then(|build| build.parse::<u32>().ok())
            .is_some_and(|build| build >= 22_000)
    })
}

fn taskbar_is_dark() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("SystemUsesLightTheme"))
        .map_or(true, |light| light == 0)
}

struct Taskbar {
    band: HWND,
    task_buttons: HWND,
    band_width: i32,
    band_height: i32,
    /// Task buttons relative to the band.
    buttons: Rect,
    horizontal: bool,
}

fn rect_of(window: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: valid out pointer; a stale handle only makes the call fail.
    unsafe { GetWindowRect(window, &mut rect) }.ok()?;
    Some(rect)
}

impl Taskbar {
    fn find() -> Option<Self> {
        // SAFETY: plain window lookups.
        unsafe {
            let shell = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).ok()?;
            let band = FindWindowExW(Some(shell), None, w!("ReBarWindow32"), PCWSTR::null()).ok()?;
            let task_buttons = FindWindowExW(Some(band), None, w!("MSTaskSwWClass"), PCWSTR::null()).ok()?;
            let band_rect = rect_of(band)?;
            let mut buttons = rect_of(task_buttons)?;
            let mut points = [POINT { x: buttons.left, y: buttons.top }, POINT { x: buttons.right, y: buttons.bottom }];
            MapWindowPoints(None, Some(band), &mut points);
            buttons = RECT { left: points[0].x, top: points[0].y, right: points[1].x, bottom: points[1].y };
            let band_width = band_rect.right - band_rect.left;
            let band_height = band_rect.bottom - band_rect.top;
            Some(Self {
                band,
                task_buttons,
                band_width,
                band_height,
                buttons: Rect {
                    x: buttons.left,
                    y: buttons.top,
                    width: buttons.right - buttons.left,
                    height: buttons.bottom - buttons.top,
                },
                horizontal: band_width > band_height,
            })
        }
    }

    fn move_task_buttons(&self, rect: Rect) {
        // SAFETY: moves a window of Explorer within its parent, as Explorer itself does.
        if let Err(error) = unsafe { MoveWindow(self.task_buttons, rect.x, rect.y, rect.width, rect.height, true) } {
            log::warn!("Moving the task buttons failed: {error}");
        }
    }
}

/// Premultiplied BGRA pixels.
struct Canvas {
    pixels: Vec<[u8; 4]>,
    width: i32,
    height: i32,
}

#[derive(Clone, Copy)]
struct Color {
    r: u8,
    g: u8,
    b: u8,
}

const WHITE: Color = Color { r: 0xFF, g: 0xFF, b: 0xFF };
const DARK: Color = Color { r: 0x1B, g: 0x1B, b: 0x1B };
const ALARM: Color = Color { r: 0xFF, g: 0x3B, b: 0x30 };
const CHARGING: Color = Color { r: 0x34, g: 0xC7, b: 0x59 };

impl Canvas {
    fn new(width: i32, height: i32) -> Self {
        let count = usize::try_from(width.max(0) * height.max(0)).unwrap_or(0);
        Self { pixels: vec![[0; 4]; count], width, height }
    }

    /// Paints `color` over pixel (x, y) with coverage 0..=1.
    fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || coverage <= 0.0 {
            return;
        }
        let coverage = coverage.min(1.0);
        let index = usize::try_from(y * self.width + x).unwrap_or(0);
        let pixel = &mut self.pixels[index];
        let keep = 1.0 - coverage;
        let channel =
            |source: u8, destination: u8| (f32::from(source) * coverage + f32::from(destination) * keep).round() as u8;
        *pixel = [
            channel(color.b, pixel[0]),
            channel(color.g, pixel[1]),
            channel(color.r, pixel[2]),
            channel(0xFF, pixel[3]),
        ];
    }

    fn fill(&mut self, rect: Rect, color: Color) {
        for y in rect.y..rect.y + rect.height {
            for x in rect.x..rect.x + rect.width {
                self.blend(x, y, color, 1.0);
            }
        }
    }

    fn circle(&mut self, rect: Rect, color: Color) {
        let radius = rect.width as f32 / 2.0;
        let (cx, cy) = (rect.x as f32 + radius, rect.y as f32 + radius);
        for y in rect.y..rect.y + rect.height {
            for x in rect.x..rect.x + rect.width {
                let distance = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                self.blend(x, y, color, radius - distance + 0.5);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Font {
    pixel_height: i32,
    bold: bool,
    centred: bool,
}

/// GDI text drawn white on black into a DIB; the brightness is the coverage.
struct TextPainter {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut [u8; 4],
    width: i32,
    height: i32,
}

impl TextPainter {
    fn new(width: i32, height: i32) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: GDI objects are released in `Drop`; `bits` points into the DIB, which lives
        // as long as `bitmap`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            SelectObject(dc, bitmap.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            Some(Self { dc, bitmap, bits: bits.cast(), width, height })
        }
    }

    fn pixels(&mut self) -> &mut [[u8; 4]] {
        let count = usize::try_from(self.width * self.height).unwrap_or(0);
        // SAFETY: the DIB holds exactly width * height 32-bit pixels.
        unsafe { std::slice::from_raw_parts_mut(self.bits, count) }
    }

    /// Draws `text` into `rect` and paints it onto `canvas` in `color`.
    fn text(&mut self, canvas: &mut Canvas, text: &str, rect: Rect, font: Font, color: Color) {
        self.pixels().fill([0; 4]);
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut bounds = RECT { left: rect.x, top: rect.y, right: rect.x + rect.width, bottom: rect.y + rect.height };
        let align = if font.centred { DT_CENTER } else { DT_LEFT };
        // SAFETY: the font is selected only during the draw and deleted afterwards.
        unsafe {
            let handle = CreateFontW(
                -font.pixel_height,
                0,
                0,
                0,
                if font.bold { FW_BOLD.0 as i32 } else { FW_NORMAL.0 as i32 },
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                FF_DONTCARE.0 as u32,
                w!("Segoe UI"),
            );
            let previous = SelectObject(self.dc, handle.into());
            DrawTextW(self.dc, &mut wide, &mut bounds, align | DT_VCENTER | DT_SINGLELINE);
            SelectObject(self.dc, previous);
            let _ = DeleteObject(handle.into());
        }
        let width = self.width;
        for (index, pixel) in self.pixels().iter().enumerate() {
            let coverage = f32::from(pixel[0].max(pixel[1]).max(pixel[2])) / 255.0;
            if coverage > 0.0 {
                let index = i32::try_from(index).unwrap_or(0);
                canvas.blend(index % width, index / width, color, coverage);
            }
        }
    }
}

impl Drop for TextPainter {
    fn drop(&mut self) {
        // SAFETY: releases what `new` created.
        unsafe {
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn scaled(value: i32, dpi: u32) -> i32 {
    (f64::from(value) * f64::from(dpi.max(1)) / 96.0).round() as i32
}

fn draw(content: &Content, width: i32, height: i32, dpi: u32) -> Option<Canvas> {
    let dark = taskbar_is_dark();
    let foreground = if dark { WHITE } else { DARK };
    let badge_text = if dark { DARK } else { WHITE };
    let pods: Vec<(&str, PodLevel)> =
        [("L", content.left), ("R", content.right)].into_iter().filter_map(|(side, pod)| Some((side, pod?))).collect();
    let mut canvas = Canvas::new(width, height);
    let mut painter = TextPainter::new(width, height)?;
    for (row, (side, pod)) in taskbar::rows(pods.len(), width, height, dpi).iter().zip(&pods) {
        canvas.circle(row.badge, foreground);
        let badge_font = Font { pixel_height: scaled(9, dpi), bold: true, centred: true };
        painter.text(&mut canvas, side, row.badge, badge_font, badge_text);
        let low = pod.level <= LOW_BATTERY;
        match content.style {
            Style::Text => {
                let color = if low { ALARM } else { foreground };
                let font = Font { pixel_height: scaled(12, dpi), bold: false, centred: false };
                painter.text(&mut canvas, &format!("{}%", pod.level), row.content, font, color);
            }
            Style::Icon => {
                let bar_height = scaled(9, dpi);
                let line = scaled(1, dpi).max(1);
                let outline = Rect {
                    y: row.content.y + (row.content.height - bar_height) / 2,
                    height: bar_height,
                    ..row.content
                };
                canvas.fill(Rect { height: line, ..outline }, foreground);
                canvas.fill(Rect { y: outline.y + outline.height - line, height: line, ..outline }, foreground);
                canvas.fill(Rect { width: line, ..outline }, foreground);
                canvas.fill(Rect { x: outline.x + outline.width - line, width: line, ..outline }, foreground);
                let inner_width = outline.width - 4 * line;
                let level_width = (inner_width * i32::from(pod.level.min(100)) + 50) / 100;
                let color = if low {
                    ALARM
                } else if pod.charging {
                    CHARGING
                } else {
                    foreground
                };
                canvas.fill(
                    Rect {
                        x: outline.x + 2 * line,
                        y: outline.y + 2 * line,
                        width: level_width,
                        height: outline.height - 4 * line,
                    },
                    color,
                );
            }
        }
    }
    Some(canvas)
}

/// Hands the canvas to Windows, which composes it with the taskbar behind it.
fn present(window: HWND, canvas: &Canvas) {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: canvas.width,
            biHeight: -canvas.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: GDI objects are created and released within this block; the copy stays within the
    // DIB, which has the canvas's size.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let mut bits: *mut c_void = std::ptr::null_mut();
        if let Ok(bitmap) = CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            std::ptr::copy_nonoverlapping(canvas.pixels.as_ptr(), bits.cast::<[u8; 4]>(), canvas.pixels.len());
            let previous = SelectObject(memory, bitmap.into());
            let size = SIZE { cx: canvas.width, cy: canvas.height };
            let source = POINT::default();
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            if let Err(error) = UpdateLayeredWindow(
                window,
                Some(screen),
                None,
                Some(&size),
                Some(memory),
                Some(&source),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            ) {
                log::warn!("Drawing the taskbar display failed: {error}");
            }
            SelectObject(memory, previous);
            let _ = DeleteObject(bitmap.into());
        }
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
    }
}

fn shared_of(window: HWND) -> Option<&'static Shared> {
    // SAFETY: the pointer was stored at creation and the `Shared` outlives the window: the thread
    // holds an `Arc` until its message loop ended.
    unsafe {
        let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Shared;
        pointer.as_ref()
    }
}

fn restore(shared: &Shared, taskbar: &Taskbar) {
    if shared.shrunk.swap(false, Ordering::Relaxed) {
        taskbar.move_task_buttons(taskbar::restored_task_buttons(
            taskbar.band_width,
            taskbar.band_height,
            taskbar.buttons,
            taskbar.horizontal,
        ));
    }
}

fn update(window: HWND, shared: &Shared) {
    let Some(bar) = Taskbar::find() else { return };
    // SAFETY: plain window queries.
    if unsafe { GetParent(window) }.ok() != Some(bar.band) {
        // Explorer restarted; the thread attaches a new window to the new taskbar.
        log::info!("The taskbar was recreated; attaching the battery display again.");
        // SAFETY: destroys our own window on its own thread.
        let _ = unsafe { DestroyWindow(window) };
        return;
    }
    let content = *shared.content.lock().unwrap_or_else(PoisonError::into_inner);
    let content = content.filter(|content| content.left.is_some() || content.right.is_some());
    let Some(content) = content else {
        // SAFETY: hides our own window.
        let _ = unsafe { ShowWindow(window, SW_HIDE) };
        restore(shared, &bar);
        return;
    };

    // SAFETY: plain query on the taskbar window.
    let dpi = unsafe { GetDpiForWindow(bar.band) };
    let layout = taskbar::layout(bar.band_width, bar.band_height, bar.buttons, dpi, bar.horizontal);
    if !is_windows_11() && bar.buttons != layout.task_buttons {
        bar.move_task_buttons(layout.task_buttons);
        shared.shrunk.store(true, Ordering::Relaxed);
    }
    let display = layout.display;
    // SAFETY: positions our own window inside its parent.
    if let Err(error) = unsafe {
        SetWindowPos(
            window,
            Some(HWND_TOP),
            display.x,
            display.y,
            display.width,
            display.height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    } {
        log::warn!("Placing the taskbar display failed: {error}");
    }
    if let Some(canvas) = draw(&content, display.width, display.height, dpi) {
        present(window, &canvas);
    }
}

extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: standard window procedure; `lparam` of WM_NCCREATE is a CREATESTRUCTW.
    unsafe {
        match message {
            WM_NCCREATE => {
                let create = &*(lparam.0 as *const CREATESTRUCTW);
                SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
                return DefWindowProcW(window, message, wparam, lparam);
            }
            WM_APP_UPDATE | WM_TIMER => {
                if let Some(shared) = shared_of(window) {
                    update(window, shared);
                }
                return LRESULT(0);
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                if let Some(shared) = shared_of(window) {
                    (shared.on_click)(if message == WM_LBUTTONUP { Click::Left } else { Click::Right });
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                let _ = DestroyWindow(window);
                return LRESULT(0);
            }
            WM_DESTROY => {
                let _ = KillTimer(Some(window), TIMER_ID);
                if let (Some(shared), Some(bar)) = (shared_of(window), Taskbar::find()) {
                    restore(shared, &bar);
                }
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

fn class_name() -> Option<PCWSTR> {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    let name = w!("AirPodsDesktopTaskbarBattery");
    let registered = *REGISTERED.get_or_init(|| {
        // SAFETY: registers a class with a static name and our window procedure.
        unsafe {
            let Ok(module) = GetModuleHandleW(None) else { return false };
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: HINSTANCE(module.0),
                lpszClassName: name,
                ..Default::default()
            };
            RegisterClassW(&class) != 0
        }
    });
    registered.then_some(name)
}

fn run(shared: &Arc<Shared>) {
    let Some(class) = class_name() else {
        log::error!("Registering the taskbar display class failed.");
        return;
    };
    while !shared.closing.load(Ordering::Relaxed) {
        let Some(bar) = Taskbar::find() else {
            wait(shared, REATTACH_DELAY);
            continue;
        };
        // SAFETY: creates a child window of the taskbar band, owned by this thread; the pointer
        // to `shared` stays valid while the window exists (see `shared_of`).
        let window = unsafe {
            let module = GetModuleHandleW(None).ok();
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE,
                class,
                &HSTRING::from("AirPodsDesktop"),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                0,
                0,
                Some(bar.band),
                None,
                module.map(|module| HINSTANCE(module.0)),
                Some(Arc::as_ptr(shared).cast()),
            )
        };
        let window = match window {
            Ok(window) => window,
            Err(error) => {
                log::warn!("Creating the taskbar display failed: {error}");
                wait(shared, REATTACH_DELAY);
                continue;
            }
        };
        shared.hwnd.store(window.0 as isize, Ordering::Relaxed);
        // SAFETY: timer and messages for our own window; the loop ends when it is destroyed.
        unsafe {
            SetTimer(Some(window), TIMER_ID, CHECK_INTERVAL_MS, None);
            let _ = PostMessageW(Some(window), WM_APP_UPDATE, WPARAM(0), LPARAM(0));
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        shared.hwnd.store(0, Ordering::Relaxed);
        if !shared.closing.load(Ordering::Relaxed) {
            wait(shared, REATTACH_DELAY);
        }
    }
}

fn wait(shared: &Shared, duration: Duration) {
    let step = Duration::from_millis(100);
    let mut waited = Duration::ZERO;
    while waited < duration && !shared.closing.load(Ordering::Relaxed) {
        std::thread::sleep(step);
        waited += step;
    }
}

/// The running display. Dropping it removes the display and restores the task buttons.
pub struct TaskbarDisplay {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl TaskbarDisplay {
    /// `on_click` runs on the display's thread and must return quickly.
    pub fn start(on_click: impl Fn(Click) + Send + Sync + 'static) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            content: Mutex::new(None),
            hwnd: AtomicIsize::new(0),
            closing: AtomicBool::new(false),
            shrunk: AtomicBool::new(false),
            on_click: Box::new(on_click),
        });
        let thread = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new().name("taskbar".into()).spawn(move || run(&shared))?
        };
        Ok(Self { shared, thread: Some(thread) })
    }

    fn post(&self, message: u32) {
        let window = HWND(self.shared.hwnd.load(Ordering::Relaxed) as *mut c_void);
        // SAFETY: posting to a window handle that may be stale only fails.
        unsafe {
            if !window.is_invalid() && IsWindow(Some(window)).as_bool() {
                let _ = PostMessageW(Some(window), message, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Shows `content`, or hides the display for `None`.
    pub fn set(&self, content: Option<Content>) {
        {
            let mut current = self.shared.content.lock().unwrap_or_else(PoisonError::into_inner);
            if *current == content {
                return;
            }
            *current = content;
        }
        self.post(WM_APP_UPDATE);
    }
}

impl Drop for TaskbarDisplay {
    fn drop(&mut self) {
        self.shared.closing.store(true, Ordering::Relaxed);
        self.post(WM_CLOSE);
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                log::error!("The taskbar display thread panicked.");
            }
        }
    }
}
