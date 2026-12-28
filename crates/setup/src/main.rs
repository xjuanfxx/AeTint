//! AeTint-Setup.exe: instala AeTint para el usuario en %LOCALAPPDATA%\Programs\AeTint (sin permisos de
//! administrador), con accesos directos y entrada en Configuración → Aplicaciones.
//!
//!   AeTint-Setup.exe              instala, o actualiza si ya estaba
//!   AeTint-Setup.exe --update     lo lanza AeTint para actualizarse: ventana pequeña, sin preguntas
//!   AeTint-Setup.exe --uninstall  la copia que se deja en la carpeta de instalación hace de desinstalador
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gfx;
#[cfg(feature = "rehearsal")]
mod render;
mod scene;
mod work;

use scene::{Act, Mode, Phase, Scene};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

const REPO: &str = "https://github.com/xjuanfxx/AeTint";
const DRAG_TIMER: usize = 1;

struct App {
    hwnd: HWND,
    scene: Scene,
    rt: Option<ID2D1HwndRenderTarget>,
    dpi: f32,
    /// tamaño que tiene la ventana, para cambiarlo cuando la escena cambia
    size: (f32, f32),
    border: u32,
    pressed: Option<Act>,
    last: Instant,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

impl App {
    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn paint(&mut self) {
        if self.draw().is_err() {
            // la tarjeta gráfica se reinició o cambió: se vuelve a crear en el próximo dibujo
            self.rt = None;
            self.scene.forget();
            self.redraw();
        }
    }

    fn draw(&mut self) -> windows::core::Result<()> {
        unsafe {
            let mut rc = RECT::default();
            GetClientRect(self.hwnd, &mut rc)?;
            let px = D2D_SIZE_U { width: rc.right.max(1) as u32, height: rc.bottom.max(1) as u32 };
            if self.rt.is_none() {
                let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: px, presentOptions: D2D1_PRESENT_OPTIONS_NONE };
                self.rt = Some(self.scene.d2d().CreateHwndRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES::default(), &hp)?);
            }
            let rt = self.rt.clone().unwrap();
            if rt.GetPixelSize() != px {
                rt.Resize(&px)?;
            }
            rt.SetDpi(self.dpi, self.dpi);
            rt.BeginDraw();
            let r = self.scene.paint(&rt.cast()?);
            rt.EndDraw(None, None)?;
            r
        }
    }

    /// Un paso de la animación. Devuelve si hay que terminar (la ventana pequeña ya cumplió).
    fn step(&mut self) -> bool {
        let dt = self.last.elapsed().as_secs_f32().min(0.05);
        self.last = Instant::now();
        let over = self.scene.tick(dt);
        let c = self.scene.frame_color();
        if c != self.border {
            self.border = c;
            unsafe {
                let _ = DwmSetWindowAttribute(self.hwnd, DWMWINDOWATTRIBUTE(34), &c as *const _ as *const _, 4);
            }
        }
        over
    }

    fn act(&mut self, a: Act) {
        match a {
            Act::Main if self.scene.phase == Phase::Done => {
                if self.scene.mode != Mode::Uninstall {
                    work::launch();
                }
                self.close();
            }
            Act::Main => {
                self.last = Instant::now();
                self.scene.begin();
            }
            Act::Option(i) => self.scene.toggle(i),
            Act::GitHub => unsafe {
                let url = gfx::wide(REPO);
                ShellExecuteW(None, w!("open"), gfx::pw(&url), None, None, SW_SHOWNORMAL);
            },
            Act::Minimize => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0));
            },
            Act::Close => self.close(),
        }
        self.redraw();
    }

    fn close(&self) {
        // a medias, no: dejaría AeTint a medio copiar
        if self.scene.phase != Phase::Working {
            unsafe { PostQuitMessage(0) }
        }
    }
}

/// Coloca la ventana centrada donde estaba (o en el monitor del ratón), con el tamaño de la escena.
fn place(hwnd: HWND, size: (f32, f32), dpi: f32) {
    unsafe {
        let mut old = RECT::default();
        let _ = GetWindowRect(hwnd, &mut old);
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (w, h) = ((size.0 * dpi / 96.0).round() as i32, (size.1 * dpi / 96.0).round() as i32);
        let wa = mi.rcWork;
        let x = ((old.left + old.right - w) / 2).clamp(wa.left, (wa.right - w).max(wa.left));
        let y = ((old.top + old.bottom - h) / 2).clamp(wa.top, (wa.bottom - h).max(wa.top));
        let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let point = |a: &App| ((lp.0 as i16) as f32 * 96.0 / a.dpi, ((lp.0 >> 16) as i16) as f32 * 96.0 / a.dpi);
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                with(|a| a.paint());
                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            // mientras se arrastra, Windows no devuelve el control: la animación sigue con un temporizador
            WM_ENTERSIZEMOVE => {
                SetTimer(Some(hwnd), DRAG_TIMER, 15, None);
            }
            WM_EXITSIZEMOVE => {
                let _ = KillTimer(Some(hwnd), DRAG_TIMER);
            }
            WM_TIMER => {
                with(|a| {
                    if a.scene.animating() {
                        a.step();
                        a.redraw();
                    }
                });
            }
            WM_MOUSEMOVE => {
                with(|a| {
                    let (x, y) = point(a);
                    if a.scene.hover(a.scene.at(x, y)) {
                        a.last = Instant::now();
                        a.redraw();
                    }
                });
                let mut e = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut e);
            }
            WM_MOUSELEAVE => {
                with(|a| {
                    a.scene.hover(None);
                    a.last = Instant::now();
                    a.redraw();
                });
            }
            WM_SETCURSOR if (lp.0 & 0xffff) as u32 == HTCLIENT => {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = ScreenToClient(hwnd, &mut pt);
                let hand = with(|a| a.scene.at(pt.x as f32 * 96.0 / a.dpi, pt.y as f32 * 96.0 / a.dpi).is_some()).unwrap_or(false);
                if let Ok(c) = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) {
                    SetCursor(Some(c));
                }
                return LRESULT(1);
            }
            WM_LBUTTONDOWN => {
                let free = with(|a| {
                    let (x, y) = point(a);
                    a.pressed = a.scene.at(x, y);
                    a.scene.focus = None;
                    a.redraw();
                    a.pressed.is_none()
                });
                // de cualquier hueco se puede arrastrar
                if free == Some(true) {
                    let _ = ReleaseCapture();
                    let _ = PostMessageW(Some(hwnd), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
                }
            }
            WM_LBUTTONUP => {
                with(|a| {
                    let (x, y) = point(a);
                    let up = a.scene.at(x, y);
                    if let Some(act) = a.pressed.take().filter(|p| up == Some(*p)) {
                        a.act(act);
                    }
                });
            }
            WM_KEYDOWN => {
                with(|a| match VIRTUAL_KEY(wp.0 as u16) {
                    VK_ESCAPE => a.act(Act::Close),
                    VK_TAB => {
                        a.scene.next_focus(GetKeyState(VK_SHIFT.0 as i32) < 0);
                        a.redraw();
                    }
                    // con la tecla mantenida no se repite: Instalar y Abrir están en el mismo sitio
                    VK_RETURN | VK_SPACE if lp.0 & (1 << 30) == 0 => {
                        let main = (wp.0 as u16 == VK_RETURN.0).then_some(Act::Main);
                        if let Some(act) = a.scene.focus.or(main).filter(|x| a.scene.controls().iter().any(|c| c.0 == *x)) {
                            a.act(act);
                        }
                    }
                    _ => {}
                });
            }
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                with(|a| a.dpi = (wp.0 & 0xffff) as f32);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_CLOSE => {
                with(|a| a.close());
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |x: &str| args.iter().any(|a| a == x);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    #[cfg(feature = "rehearsal")]
    if let Some(i) = args.iter().position(|a| a == "--render") {
        return render::all(&args[i + 1]);
    }
    let mode = if has("--uninstall") {
        Mode::Uninstall
    } else if has("--update") {
        Mode::Update
    } else {
        Mode::Install
    };
    let removed = run(mode)?;
    if removed {
        work::delete_install_dir_after_exit();
    }
    Ok(())
}

/// La ventana, hasta que se cierra. Devuelve si AeTint quedó desinstalado.
fn run(mode: Mode) -> windows::core::Result<bool> {
    unsafe {
        let mut scene = Scene::new(mode)?;
        let mut motion = windows::core::BOOL(1);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut motion as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        scene.motion = motion.as_bool();
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let icon = |m, n| LoadImageW(Some(inst), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(m), GetSystemMetrics(n), LR_DEFAULTCOLOR).map(|h| HICON(h.0)).unwrap_or_default();
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            hIcon: icon(SM_CXICON, SM_CYICON),
            hIconSm: icon(SM_CXSMICON, SM_CYSMICON),
            lpszClassName: w!("AeTintSetup"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        // centrada en el monitor del ratón
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let (dpi, size) = (dx as f32, scene.size());
        let wa = mi.rcWork;
        let hwnd = CreateWindowExW(WS_EX_APPWINDOW, w!("AeTintSetup"), w!("AeTint Setup"), WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU, (wa.left + wa.right) / 2, (wa.top + wa.bottom) / 2, 0, 0, None, None, Some(inst), None)?;
        place(hwnd, size, dpi);
        for (k, v) in [(33, 2u32), (20, 1)] {
            let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(k), &v as *const _ as *const _, 4);
        }
        // actualizando no hay nada que preguntar
        if mode == Mode::Update {
            scene.begin();
        }
        APP.with(|a| *a.borrow_mut() = Some(App { hwnd, scene, rt: None, dpi, size, border: 1, pressed: None, last: Instant::now() }));
        with(|a| {
            a.step();
        });
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);

        let mut msg = MSG::default();
        'open: loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'open;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if with(|a| a.scene.animating()) != Some(true) {
                // sin nada que mover no se gasta procesador
                let _ = WaitMessage();
                with(|a| a.last = Instant::now());
                continue;
            }
            let t0 = Instant::now();
            if with(|a| a.step()) == Some(true) {
                work::launch();
                break;
            }
            // si la actualización falla, la ventana crece para contarlo
            let grown = with(|a| (a.scene.size() != a.size).then(|| (a.size = a.scene.size(), a.dpi)));
            if let Some(Some((_, dpi))) = grown {
                let size = with(|a| a.size).unwrap();
                place(hwnd, size, dpi);
            }
            with(|a| a.paint());
            // normalmente espera al refresco de la pantalla; minimizada, no
            if t0.elapsed() < Duration::from_millis(4) {
                std::thread::sleep(Duration::from_millis(8));
            }
        }
        // Direct2D falla si se libera cuando el proceso ya se está cerrando
        let app = APP.with(|a| a.borrow_mut().take());
        Ok(app.is_some_and(|a| a.scene.mode == Mode::Uninstall && a.scene.phase == Phase::Done))
    }
}
