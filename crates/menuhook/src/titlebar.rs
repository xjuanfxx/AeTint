//! Barra de título propia, de vidrio o plana: tres botones a la derecha, cada uno justo encima del de Windows, el título
//! a la izquierda y un fondo que deja pasar un poco del fondo de escritorio.
//!
//! La ventana de After Effects no se cambia: encima de su barra de título se pone una tira propia (una ventana que le
//! pertenece). Los clics la atraviesan y le llegan a la barra de verdad, así que mover, estirar, el doble clic y el
//! acople de Windows funcionan igual; la tira solo se queda con sus tres botones y con la zona donde están los de
//! Windows, que quedan tapados.

use crate::{bgr, colors, log, title_colour, wide, Colors, MODULE};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{IsWindowEnabled, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// WM_NULL con esto en wParam: «revisa tu barra de título».
pub const ASK: usize = 0xAE71_0001;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_NCMOUSELEAVE: u32 = 0x02A2;
const DWMWA_CAPTION_BUTTON_BOUNDS: u32 = 5;
const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;

/// Ancho de un botón de Windows a 96 ppp, por si no se puede preguntar.
const CELL: f32 = 46.0;

#[derive(Clone, Copy)]
struct Strip {
    win: isize,
    active: bool,
    /// el botón que señala el ratón
    over: Option<usize>,
    pressed: Option<usize>,
    /// dónde está y de qué tamaño es
    at: (i32, i32, i32, i32),
    /// ancho de cada botón: el mismo que el de Windows que tapa
    cell: f32,
}

static STRIPS: Mutex<Option<HashMap<isize, Strip>>> = Mutex::new(None);

fn strip(main: HWND) -> Option<Strip> {
    STRIPS.lock().unwrap().as_ref()?.get(&(main as isize)).copied()
}

fn change(main: HWND, f: impl FnOnce(&mut Strip)) {
    if let Some(s) = STRIPS.lock().unwrap().as_mut().and_then(|g| g.get_mut(&(main as isize))) {
        f(s);
    }
}

/// El botón de maximizar, visto desde la ventana principal. Windows 11 abre su menú de acomodar ventanas cuando la
/// ventana dice que el ratón está en HTMAXBUTTON, y ese botón ya no está donde Windows cree: se contesta aquí.
pub unsafe fn before(main: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_NCHITTEST | WM_NCMOUSEMOVE | WM_NCMOUSELEAVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK | WM_NCLBUTTONUP) || crate::windows_build() < 22000 {
        return None;
    }
    let s = strip(main).filter(|s| IsWindowVisible(s.win as HWND) != 0)?;
    let set = |over: Option<usize>, pressed: Option<usize>| {
        if s.over != over || s.pressed != pressed {
            change(main, |s| (s.over, s.pressed) = (over, pressed));
            if let Some(c) = colors() {
                paint(main, &c);
            }
        }
    };
    if msg == WM_NCMOUSELEAVE {
        // si el ratón pasó a otro botón de la tira, ella ya lo sabe
        if s.over == Some(1) || s.pressed == Some(1) {
            set(None, None);
        }
        return None;
    }
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    let at = button(x - s.at.0, y - s.at.1, s.at.2, s.at.3, s.cell);
    match msg {
        WM_NCHITTEST => return at.map(|b| [HTMINBUTTON, HTMAXBUTTON, HTCLOSE][b] as LRESULT),
        // Manda el botón que se ve, diga Windows lo que diga (`wp`): él reparte los clics con sus propias medidas, y si
        // se le dejara, uno en maximizar podría cerrar el programa. El clic no pasa nunca.
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if at.is_some() => set(at, at),
        WM_NCLBUTTONUP if at.is_some() => {
            set(at, None);
            if s.pressed == at && IsWindowEnabled(main) != 0 {
                act(main, at.unwrap_or(1));
            }
        }
        WM_NCMOUSEMOVE if at == Some(1) => {
            set(at, s.pressed);
            // para enterarse de cuándo se va
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: main, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            // Windows también tiene que verlo, para abrir su menú
            return None;
        }
        _ => {
            if s.over == Some(1) || s.pressed == Some(1) {
                set(None, None);
            }
            // fuera de los nuestros, los de Windows están tapados: tampoco valen
            return (msg != WM_NCMOUSEMOVE && matches!(wp as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE)).then_some(0);
        }
    }
    Some(0)
}

/// Lo que hace cada botón.
unsafe fn act(main: HWND, b: usize) {
    let cmd = [SC_MINIMIZE, if IsZoomed(main) != 0 { SC_RESTORE } else { SC_MAXIMIZE }, SC_CLOSE][b];
    PostMessageW(main, WM_SYSCOMMAND, cmd as WPARAM, 0);
}

/// Después de que la ventana principal atienda un mensaje: la tira la sigue.
pub unsafe fn after(main: HWND, msg: u32, wp: WPARAM) {
    let ours = match msg {
        WM_WINDOWPOSCHANGED | WM_NCACTIVATE | WM_SETTEXT | WM_DPICHANGED | WM_STYLECHANGED | WM_SHOWWINDOW => true,
        WM_NULL => wp == ASK,
        _ => false,
    };
    if !ours {
        return;
    }
    if msg == WM_NCACTIVATE {
        change(main, |s| s.active = wp != 0);
    }
    update(main);
}

/// El sitio de la barra de título en pantalla, o nada si ahora no se ve.
unsafe fn caption(main: HWND) -> Option<RECT> {
    let style = GetWindowLongW(main, GWL_STYLE) as u32;
    if IsWindowVisible(main) == 0 || IsIconic(main) != 0 || style & WS_CAPTION != WS_CAPTION || GetMenu(main).is_null() || !GetWindow(main, GW_OWNER).is_null() {
        return None;
    }
    let mut r: RECT = std::mem::zeroed();
    if DwmGetWindowAttribute(main, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut c_void, 16) != 0 {
        return None;
    }
    let mut bar: MENUBARINFO = std::mem::zeroed();
    bar.cbSize = std::mem::size_of::<MENUBARINFO>() as u32;
    if GetMenuBarInfo(main, OBJID_MENU, 0, &mut bar) == 0 {
        return None;
    }
    if IsZoomed(main) != 0 {
        // maximizada, la ventana se sale un poco del monitor
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
            r = RECT { left: r.left.max(mi.rcMonitor.left), top: r.top.max(mi.rcMonitor.top), right: r.right.min(mi.rcMonitor.right), bottom: r.bottom };
        }
    }
    r.bottom = bar.rcBar.top;
    (r.bottom - r.top >= 12 && r.right - r.left >= 120).then_some(r)
}

unsafe fn update(main: HWND) {
    let c = colors().filter(|c| c.glass_title || c.flat_title);
    let (Some(c), Some(r)) = (c, caption(main)) else {
        if let Some(s) = strip(main).filter(|s| IsWindowVisible(s.win as HWND) != 0) {
            ShowWindow(s.win as HWND, SW_HIDE);
            repaint_bar(main);
        }
        return;
    };
    if strip(main).is_none() {
        let Some(win) = create(main) else { return };
        let s = Strip { win, active: GetForegroundWindow() == main, over: None, pressed: None, at: (0, 0, 0, 0), cell: 0.0 };
        STRIPS.lock().unwrap().get_or_insert_with(HashMap::new).insert(main as isize, s);
        log(&format!("barra de título de vidrio en {:#x}", main as isize));
    }
    let at = (r.left, r.top, r.right - r.left, r.bottom - r.top);
    let cell = native_cell(main);
    let mut moved = false;
    change(main, |s| {
        moved = s.at != at;
        s.at = at;
        s.cell = cell;
    });
    paint(main, &c);
    if let Some(s) = strip(main) {
        let hidden = IsWindowVisible(s.win as HWND) == 0;
        if hidden {
            ShowWindow(s.win as HWND, SW_SHOWNOACTIVATE);
        }
        if hidden || moved {
            repaint_bar(main);
        }
    }
}

unsafe fn create(main: HWND) -> Option<isize> {
    let class = wide("AeTintTitle");
    let module = MODULE.load(std::sync::atomic::Ordering::Relaxed) as HINSTANCE;
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.style = CS_DBLCLKS;
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = module;
    wc.lpszClassName = class.as_ptr();
    wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
    RegisterClassW(&wc); // si ya estaba, sigue valiendo
    let w = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 0, 0, main, std::ptr::null_mut(), module, std::ptr::null());
    (!w.is_null()).then_some(w as isize)
}

/// Lo que mide de ancho cada botón de Windows en esta ventana. Los nuestros van justo encima de los suyos: si uno
/// quedara a caballo entre dos, un clic en maximizar podría acabar en el de cerrar.
unsafe fn native_cell(main: HWND) -> f32 {
    let usual = CELL * GetDpiForWindow(main).max(96) as f32 / 96.0;
    let mut b: RECT = std::mem::zeroed();
    let known = DwmGetWindowAttribute(main, DWMWA_CAPTION_BUTTON_BOUNDS, &mut b as *mut _ as *mut c_void, 16) == 0;
    let w = (b.right - b.left) as f32 / 3.0;
    if known && w > usual * 0.7 && w < usual * 1.4 { w } else { usual }
}

/// De dónde a dónde va cada botón (0 minimizar, 1 maximizar, 2 cerrar) en una tira de ancho `w`.
fn span(i: usize, w: i32, cell: f32) -> (f32, f32) {
    let right = w as f32 - cell * (2 - i) as f32;
    ((right - cell).round(), right.round())
}

/// Qué botón hay en (x, y) de la tira.
fn button(x: i32, y: i32, w: i32, h: i32, cell: f32) -> Option<usize> {
    (0..3).find(|i| {
        let (a, b) = span(*i, w, cell);
        x as f32 >= a && (x as f32) < b && y >= 0 && y < h
    })
}

unsafe extern "system" fn proc(win: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let main = GetWindow(win, GW_OWNER);
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    let s = strip(main);
    let repaint = || {
        if let Some(c) = colors() {
            paint(main, &c);
        }
    };
    match msg {
        WM_NCDESTROY => {
            if let Some(g) = STRIPS.lock().unwrap().as_mut() {
                g.retain(|_, s| s.win != win as isize);
            }
        }
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => {
            let Some(s) = s else { return HTTRANSPARENT as LRESULT };
            // maximizar le llega a la ventana de verdad: así Windows 11 enseña su menú de acomodar ventanas
            if crate::windows_build() >= 22000 && button(x - s.at.0, y - s.at.1, s.at.2, s.at.3, s.cell) == Some(1) && s.pressed.is_none() {
                return HTTRANSPARENT as LRESULT;
            }
            // los botones de Windows siguen debajo: que no reciban el clic
            return if x as f32 >= s.at.0 as f32 + span(0, s.at.2, s.cell).0 { HTCLIENT as LRESULT } else { HTTRANSPARENT as LRESULT };
        }
        WM_MOUSEMOVE => {
            let over = s.and_then(|s| button(x, y, s.at.2, s.at.3, s.cell));
            if s.is_some_and(|s| s.over != over) {
                change(main, |s| s.over = over);
                repaint();
            }
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: win, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            return 0;
        }
        WM_MOUSELEAVE => {
            // en Windows 11, maximizar lo lleva la ventana principal (ver `before`)
            if s.is_some_and(|s| s.over == Some(1)) && crate::windows_build() >= 22000 {
                return 0;
            }
            change(main, |s| s.over = None);
            repaint();
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let Some(s) = s else { return 0 };
            match button(x, y, s.at.2, s.at.3, s.cell) {
                Some(b) => {
                    change(main, |s| s.pressed = Some(b));
                    SetCapture(win);
                    repaint();
                }
                None => {
                    // el resto de la tira es barra: se mueve la ventana o, con doble clic, se maximiza
                    let mut p = POINT { x, y };
                    ClientToScreen(win, &mut p);
                    SetForegroundWindow(main);
                    let m = if msg == WM_LBUTTONDOWN { WM_NCLBUTTONDOWN } else { WM_NCLBUTTONDBLCLK };
                    PostMessageW(main, m, HTCAPTION as WPARAM, ((p.y as u32) << 16 | (p.x as u32 & 0xffff)) as LPARAM);
                }
            }
            return 0;
        }
        WM_LBUTTONUP => {
            let Some(s) = s else { return 0 };
            if let Some(b) = s.pressed {
                change(main, |s| s.pressed = None);
                ReleaseCapture();
                repaint();
                // si se suelta fuera del botón, no pasa nada
                if button(x, y, s.at.2, s.at.3, s.cell) == Some(b) && IsWindowEnabled(main) != 0 {
                    act(main, b);
                }
            }
            return 0;
        }
        WM_CAPTURECHANGED => change(main, |s| s.pressed = None),
        WM_RBUTTONUP => {
            let mut p = POINT { x, y };
            ClientToScreen(win, &mut p);
            PostMessageW(main, WM_NCRBUTTONUP, HTCAPTION as WPARAM, ((p.y as u32) << 16 | (p.x as u32 & 0xffff)) as LPARAM);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(win, msg, wp, lp)
}

// ── dibujo

/// La letra del título: Archivo, la misma de AeTint. Va dentro de la DLL y solo la ve este programa (cacheada por DPI).
unsafe fn title_font(dpi: f32) -> HFONT {
    static ARCHIVO: &[u8] = include_bytes!("../../../ui/fonts/ArchivoExpanded-SemiBold.ttf");
    static FONTS: Mutex<Vec<(i32, isize)>> = Mutex::new(Vec::new());
    let size = (11.5 * dpi).round() as i32;
    let mut f = FONTS.lock().unwrap();
    if f.is_empty() {
        let mut n = 0u32;
        AddFontMemResourceEx(ARCHIVO.as_ptr() as *const c_void, ARCHIVO.len() as u32, std::ptr::null(), &mut n);
    }
    if let Some((_, h)) = f.iter().find(|(s, _)| *s == size) {
        return *h as HFONT;
    }
    let face = wide("Archivo Expanded SemiBold");
    let h = CreateFontW(-size, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, ANTIALIASED_QUALITY as _, 0, face.as_ptr());
    f.push((size, h as isize));
    h
}

fn lum(v: [f32; 3]) -> f32 {
    0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]
}

/// COLORREF → rojo, verde y azul.
fn rgb(c: u32) -> [f32; 3] {
    let b = bgr(c);
    [b[2], b[1], b[0]]
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

const WALL: (usize, usize) = (48, 27);

/// El fondo de escritorio, muy reducido (así ya sale desenfocado). Se lee otra vez si cambia.
unsafe fn wallpaper() -> Vec<[f32; 3]> {
    type Key = (Vec<u16>, Option<std::time::SystemTime>);
    static LAST: Mutex<Option<(Key, Vec<[f32; 3]>)>> = Mutex::new(None);
    let mut path = vec![0u16; 1024];
    SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, path.as_mut_ptr() as *mut c_void, 0);
    let n = path.iter().position(|c| *c == 0).unwrap_or(0);
    path.truncate(n + 1);
    let when = std::fs::metadata(String::from_utf16_lossy(&path[..n])).and_then(|m| m.modified()).ok();
    let key = (path, when);
    let mut last = LAST.lock().unwrap();
    if let Some((k, v)) = last.as_ref() {
        if *k == key {
            return v.clone();
        }
    }
    let mut v = read_image(&key.0).unwrap_or_else(|| vec![rgb(GetSysColor(COLOR_DESKTOP)); WALL.0 * WALL.1]);
    for _ in 0..2 {
        let from = v.clone();
        for (i, o) in v.iter_mut().enumerate() {
            let (x, y) = ((i % WALL.0) as i32, (i / WALL.0) as i32);
            let mut sum = [0f32; 3];
            for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
                let p = from[(y + dy).clamp(0, WALL.1 as i32 - 1) as usize * WALL.0 + (x + dx).clamp(0, WALL.0 as i32 - 1) as usize];
                sum = std::array::from_fn(|i| sum[i] + p[i] / 9.0);
            }
            *o = sum;
        }
    }
    *last = Some((key, v.clone()));
    v
}

unsafe fn read_image(path: &[u16]) -> Option<Vec<[f32; 3]>> {
    if path.len() < 2 {
        return None;
    }
    let mut token = 0usize;
    let mut input: GdiplusStartupInput = std::mem::zeroed();
    input.GdiplusVersion = 1;
    if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) != 0 {
        return None;
    }
    let mut px = vec![0u32; WALL.0 * WALL.1];
    let mut img: *mut GpImage = std::ptr::null_mut();
    let mut ok = GdipLoadImageFromFile(path.as_ptr(), &mut img) == 0;
    if ok {
        let mut bmp: *mut GpBitmap = std::ptr::null_mut();
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        // 0x26200A: 32 bits con alfa
        ok = GdipCreateBitmapFromScan0(WALL.0 as i32, WALL.1 as i32, WALL.0 as i32 * 4, 0x26200A, px.as_mut_ptr() as *const u8, &mut bmp) == 0 && GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g) == 0;
        if ok {
            GdipSetInterpolationMode(g, 6); // bilineal de alta calidad: promedia al reducir
            ok = GdipDrawImageRectI(g, img, 0, 0, WALL.0 as i32, WALL.1 as i32) == 0;
            GdipDeleteGraphics(g);
        }
        if !bmp.is_null() {
            GdipDisposeImage(bmp as *mut GpImage);
        }
        GdipDisposeImage(img);
    }
    GdiplusShutdown(token);
    ok.then(|| px.iter().map(|p| [(p >> 16 & 255) as f32, (p >> 8 & 255) as f32, (p & 255) as f32]).collect())
}

/// Lo que cubre un trazo de `a` a `b` con grosor `w` en el punto `p` (0..1).
fn stroke(p: (f32, f32), a: (f32, f32), b: (f32, f32), w: f32) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    let d = ((p.0 - a.0 - dx * t).powi(2) + (p.1 - a.1 - dy * t).powi(2)).sqrt();
    (w / 2.0 - d + 0.5).clamp(0.0, 1.0)
}

/// El vidrio, columna a columna: el tono del tema con un poco de la luz y del color del escritorio que tiene detrás.
unsafe fn shade(main: HWND, x0: i32, w: i32, y: i32, c: &Colors) -> Vec<[f32; 3]> {
    let title = rgb(title_colour(c));
    let (tl, light) = (lum(title), lum(title) > 128.0);
    let wall = wallpaper();
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST), &mut mi);
    let m = mi.rcMonitor;
    let at = |v: i32, from: i32, to: i32, n: usize| (((v - from) as f32 / (to - from).max(1) as f32) * n as f32 - 0.5).clamp(0.0, n as f32 - 1.001);
    let fy = at(y, m.top, m.bottom, WALL.1);
    let room = if light { 20.0 } else { 26.0 };
    (0..w)
        .map(|x| {
            let fx = at(x0 + x, m.left, m.right, WALL.0);
            let (ix, iy) = (fx as usize, fy as usize);
            let p = |x: usize, y: usize| wall[y * WALL.0 + x];
            let v = mix(mix(p(ix, iy), p(ix + 1, iy), fx.fract()), mix(p(ix, iy + 1), p(ix + 1, iy + 1), fx.fract()), fy.fract());
            let l = lum(v);
            let to = tl + room * ((l - tl) * 0.5 / room).tanh();
            std::array::from_fn(|i| to + (title[i] - tl) * 0.8 + (v[i] - l) * 0.24)
        })
        .collect()
}

/// Lo que miden juntas la barra de título y la de menús, que son la misma hoja de vidrio.
unsafe fn sheet(main: HWND, s: &Strip) -> f32 {
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(main, &mut wr);
    crate::bar_rect(main).map_or(s.at.3, |r| (wr.top + r.bottom - s.at.1).max(s.at.3)) as f32
}

/// Hacia abajo el vidrio se va fundiendo con el fondo de la interfaz, para que no se note dónde acaba. `t`: 0 arriba, 1 abajo.
fn fall(v: [f32; 3], floor: [f32; 3], t: f32) -> [f32; 3] {
    let t = ((t - 0.2) / 0.8).clamp(0.0, 1.0);
    mix(v, floor, t * t * (3.0 - 2.0 * t))
}

/// Un grano finísimo, para que el degradado no haga bandas.
fn grain(v: [f32; 3], x: i32, y: i32) -> u32 {
    let n = (((x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663)).wrapping_mul(2654435761) >> 24) as f32 / 255.0;
    let q = v.map(|q| (q + n).clamp(0.0, 255.0) as u32);
    q[0] << 16 | q[1] << 8 | q[2]
}

/// La barra de menús es la misma hoja de vidrio que la de título: rellena `r` (en coordenadas de la ventana) y
/// devuelve lo pintado, punto a punto, o nada si la barra de vidrio no está puesta.
pub unsafe fn fill_bar(main: HWND, hdc: HDC, r: &RECT, c: &Colors) -> Option<Vec<[f32; 3]>> {
    let s = strip(main).filter(|s| c.glass_title && IsWindowVisible(s.win as HWND) != 0)?;
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 {
        return None;
    }
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(main, &mut wr);
    let tones = shade(main, wr.left + r.left, w, s.at.1 + s.at.3 / 2, c);
    let (all, floor, top) = (sheet(main, &s), rgb(c.popup), wr.top + r.top - s.at.1);
    let glass: Vec<[f32; 3]> = (0..w * h).map(|i| fall(tones[(i % w) as usize], floor, ((top + i / w) as f32 + 0.5) / all)).collect();
    let px: Vec<u32> = glass.iter().zip(0..).map(|(v, i)| grain(*v, r.left + i % w, r.top + i / w)).collect();
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    (bi.bmiHeader.biWidth, bi.bmiHeader.biHeight, bi.bmiHeader.biPlanes, bi.bmiHeader.biBitCount) = (w, -h, 1, 32);
    SetDIBitsToDevice(hdc, r.left, r.top, w as u32, h as u32, 0, 0, 0, h as u32, px.as_ptr() as *const c_void, &bi, DIB_RGB_COLORS);
    Some(glass)
}

/// La barra de menús acompaña a la tira: se repinta cuando aparece, se va o cambia de sitio.
unsafe fn repaint_bar(main: HWND) {
    RedrawWindow(main, std::ptr::null(), std::ptr::null_mut(), RDW_FRAME | RDW_INVALIDATE | RDW_NOCHILDREN);
}

unsafe fn paint(main: HWND, c: &Colors) {
    let Some(s) = strip(main) else { return };
    let (x0, y0, w, h) = s.at;
    if w <= 0 || h <= 0 {
        return;
    }
    let dpi = GetDpiForWindow(main).max(96) as f32 / 96.0;
    let screen = GetDC(std::ptr::null_mut());
    let dc = CreateCompatibleDC(screen);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    (bi.bmiHeader.biWidth, bi.bmiHeader.biHeight, bi.bmiHeader.biPlanes, bi.bmiHeader.biBitCount) = (w, -h, 1, 32);
    let mut bits: *mut c_void = std::ptr::null_mut();
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
    if bmp.is_null() || bits.is_null() {
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        return;
    }
    let old = SelectObject(dc, bmp as HGDIOBJ);
    let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);

    let get = |p: u32| [(p >> 16 & 255) as f32, (p >> 8 & 255) as f32, (p & 255) as f32];
    let put = |v: [f32; 3]| (v[0] as u32) << 16 | (v[1] as u32) << 8 | v[2] as u32;

    // ── el vidrio: el tono del tema, con un poco de la luz y del color del escritorio que tiene detrás
    let title = rgb(title_colour(c));
    let light = lum(title) > 128.0;
    let (all, floor) = (sheet(main, &s), rgb(c.popup));
    if !c.glass_title {
        px.fill(put(title));
    }
    let glass = if c.glass_title { shade(main, x0, w, y0 + h / 2, c) } else { Vec::new() };
    for (x, base) in glass.into_iter().enumerate() {
        let x = x as i32;
        for y in 0..h {
            let t = (y as f32 + 0.5) / h as f32;
            // la luz cae de arriba, con un filo fino en el canto
            let glow = (1.0 - t) * 0.045 + if y == 0 { 0.13 } else { 0.0 };
            let base = fall(base, floor, (y as f32 + 0.5) / all);
            let v = mix(base, [255.0; 3], if light { glow * 3.0 } else { glow });
            px[(y * w + x) as usize] = grain(v, x, y);
        }
    }

    // ── el título, a la izquierda como en Windows y a plomo con el primer menú
    let text = rgb(c.title_text.unwrap_or(c.text));
    let ink = if s.active { text } else { mix(title, text, 0.5) };
    let mut buf = [0u16; 512];
    let n = GetWindowTextW(main, buf.as_mut_ptr(), buf.len() as i32);
    let font = title_font(dpi);
    let old_font = SelectObject(dc, font as HGDIOBJ);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, ink[0] as u32 | (ink[1] as u32) << 8 | (ink[2] as u32) << 16);
    let side = (s.cell * 3.0) as i32 + (8.0 * dpi) as i32;
    let mut tr = RECT { left: (8.0 * dpi) as i32, top: 0, right: w - side, bottom: h };
    DrawTextW(dc, buf.as_ptr(), n, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
    SelectObject(dc, old_font);
    GdiFlush();

    // ── los tres botones
    let r = if c.glass_title { 8.0 } else { 5.0 } * dpi;
    let zoomed = IsZoomed(main) != 0;
    let accent = rgb(c.accent);
    let white = rgb(crate::glass::on_accent(c));
    for i in 0..3 {
        let over = s.over == Some(i);
        let pressed = s.pressed == Some(i) && over;
        // cuadros de esquinas suaves con el acento del tema; cerrar se pone rojo al señalarlo, como en Windows
        let (face, line, solid) = match (over, i) {
            (true, 2) => (if pressed { [196.0, 43.0, 28.0] } else { [226.0, 72.0, 77.0] }, [255.0; 3], 1.0),
            (true, _) => (if pressed { mix(accent, title, 0.25) } else { accent }, white, 1.0),
            _ if s.active => (accent, mix(accent, text, 0.55), 0.24),
            _ => (text, mix(title, text, 0.5), 0.07),
        };
        // de vidrio: deja ver la barra, con más luz arriba y un canto que se apaga hacia abajo
        let lens = c.glass_title;
        let (line, solid) = match (lens, over) {
            (true, true) => (line, if i == 2 { 0.86 } else { 0.72 }),
            (true, false) => (if s.active { mix(text, accent, 0.15) } else { line }, solid * 0.55),
            _ => (line, solid),
        };
        let (left, right) = span(i, w, s.cell);
        let gap = (2.0 * dpi).round();
        let (hw, hh) = ((right - left) / 2.0 - gap, (h as f32 / 2.0 - gap).min(13.0 * dpi));
        let (cx, cy) = ((left + right) / 2.0 - if i == 2 { gap / 2.0 } else { 0.0 }, h as f32 / 2.0);
        let a = (4.0 * dpi).round();
        let thick = 1.15 * dpi;
        // el centro de los trazos, en medio píxel: líneas nítidas
        let (gx, gy) = (cx.floor() + 0.5, cy.floor() + 0.5);
        for y in (cy - hh - 1.0).max(0.0) as i32..((cy + hh + 2.0) as i32).min(h) {
            for x in (cx - hw - 1.0).max(0.0) as i32..((cx + hw + 2.0) as i32).min(w) {
                let (px_, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (qx, qy) = ((px_ - cx).abs() - hw + r, (py - cy).abs() - hh + r);
                let d = r - (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() - qx.max(qy).min(0.0);
                let cover = (d + 0.5).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                let p = (px_ - gx, py - gy);
                let lines = |l: &[((f32, f32), (f32, f32))]| l.iter().map(|(a, b)| stroke(p, *a, *b, thick)).fold(0.0, f32::max);
                let g = match i {
                    0 => lines(&[((-a, 0.0), (a, 0.0))]),
                    1 if zoomed => {
                        // restaurar: dos cuadros, uno detrás del otro
                        let d = (a * 0.45).round();
                        lines(&[
                            ((-a, d - a), (a - d, d - a)), ((a - d, d - a), (a - d, a)), ((a - d, a), (-a, a)), ((-a, a), (-a, d - a)),
                            ((d - a, -a), (a, -a)), ((a, -a), (a, a - d)),
                        ])
                    }
                    1 => lines(&[((-a, -a), (a, -a)), ((a, -a), (a, a)), ((a, a), (-a, a)), ((-a, a), (-a, -a))]),
                    _ => lines(&[((-a, -a), (a, a)), ((-a, a), (a, -a))]),
                };
                let o = &mut px[(y * w + x) as usize];
                let under = get(*o);
                let mut v = mix(under, face, solid);
                if lens {
                    let t = ((py - cy) / hh * 0.5 + 0.5).clamp(0.0, 1.0);
                    let rim = (1.0 - (d - 0.7).abs()).max(0.0) * (0.42 - 0.30 * t);
                    let shine = 0.10 * (1.0 - t).powi(2) + 0.05 * (t - 0.75).max(0.0);
                    v = mix(v, [255.0; 3], (rim + shine) * if s.active || over { 1.0 } else { 0.5 } * if light { 1.8 } else { 1.0 });
                }
                *o = put(mix(under, mix(v, line, g), cover));
            }
        }
    }

    // ── opaco, salvo las esquinas redondas de Windows 11
    let round = if IsZoomed(main) == 0 && crate::windows_build() >= 22000 { 8.0 * dpi } else { 0.0 };
    for (i, p) in px.iter_mut().enumerate() {
        let (x, y) = ((i as i32 % w) as f32 + 0.5, (i as i32 / w) as f32 + 0.5);
        let (qx, qy) = (round - x.min(w as f32 - x), round - y);
        let a = if round > 0.0 && qx > 0.0 && qy > 0.0 { (round - (qx * qx + qy * qy).sqrt() + 0.5).clamp(0.0, 1.0) } else { 1.0 };
        *p = put(get(*p).map(|v| v * a)) | ((a * 255.0) as u32) << 24;
    }
    let (at, size, from) = (POINT { x: x0, y: y0 }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    UpdateLayeredWindow(s.win as HWND, screen, &at, &size, dc, &from, 0, &blend, ULW_ALPHA);
    SelectObject(dc, old);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(dc);
    ReleaseDC(std::ptr::null_mut(), screen);
}
