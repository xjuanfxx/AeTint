//! Fondo de vidrio para los menús (experimental, apagado salvo con `"glass": true` en menu.json).
//! No hay transparencia de verdad: justo antes de que el menú aparezca se toma lo que hay detrás, se desenfoca, se
//! curva hacia los bordes como una lente y se tiñe con el color del menú. Esa imagen hace de fondo mientras está abierto.

use super::*;

/// Lo más que se toma alrededor del menú, para que la lente tenga de dónde sacar.
const PAD: i32 = 64;
/// Cuánto llega a doblar la lente, en puntos a 96 ppp.
const BEND: f32 = 62.0;
/// El desenfoque se hace a la cuarta parte de tamaño.
const STEP: i32 = 4;
/// Hasta dónde mezcla el desenfoque: tres pasadas de dos bloques, y dos más por los bloques de la orilla y el suavizado.
const REACH: i32 = 8 * STEP;

struct Pane {
    menu: isize,
    /// esquina de la ventana en la pantalla
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    dc: isize,
    bmp: isize,
    /// BGRA de arriba abajo
    px: Vec<u32>,
}

static PANES: Mutex<Option<HashMap<isize, Pane>>> = Mutex::new(None);

unsafe fn drop_pane(p: Pane) {
    DeleteDC(p.dc as HDC);
    DeleteObject(p.bmp as HGDIOBJ);
}

pub unsafe fn forget(hwnd: HWND) {
    let p = PANES.lock().ok().and_then(|mut g| g.as_mut()?.remove(&(hwnd as isize)));
    if let Some(p) = p {
        drop_pane(p);
    }
}

pub unsafe fn dib(dc: HDC, w: i32, h: i32) -> Option<(HBITMAP, *mut u32)> {
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    let mut bits: *mut c_void = std::ptr::null_mut();
    let b = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
    if b.is_null() || bits.is_null() {
        return None;
    }
    Some((b, bits as *mut u32))
}

/// Margen que hace falta de verdad: la lente mira hacia adentro, así que solo se sale por el otro lado en los menús muy
/// chicos; en los demás basta con lo que mezcla el desenfoque. Copiar de la pantalla es lo más lento de todo. En bloques enteros.
fn margin(w: i32, h: i32, dpi: f32) -> i32 {
    let far = (BEND * 1.07 * dpi).ceil() as i32 + REACH;
    ((far - w.min(h)).clamp(REACH, PAD) + STEP - 1) / STEP * STEP
}

/// Reparte `n` trozos entre varios hilos; cada uno toma el siguiente al terminar, porque unos cuestan más que otros.
fn share<T: Send>(parts: impl Iterator<Item = T> + Send, work: impl Fn(T) + Sync) {
    let parts = Mutex::new(parts);
    let next = || parts.lock().ok().and_then(|mut p| p.next());
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    let run = || while let Some(p) = next() { work(p) };
    std::thread::scope(|s| {
        (1..n).for_each(|_| drop(s.spawn(run)));
        run();
    });
}

/// Toma lo que hay detrás del menú. Hay que llamarla antes de que se vea.
pub unsafe fn capture(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, c: &Colors) {
    if w < 8 || h < 8 || w > 6000 || h > 6000 {
        return;
    }
    let t0 = std::time::Instant::now();
    let round = 2u32; // DWMWCP_ROUND
    DwmSetWindowAttribute(hwnd, 33, &round as *const u32 as *const c_void, 4);
    let menu = SendMessageW(hwnd, MN_GETHMENU_, 0, 0) as isize;
    let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
    let pad = margin(w, h, dpi);
    let (sw, sh) = (w + pad * 2, h + pad * 2);
    let screen = GetDC(std::ptr::null_mut());
    let dc = CreateCompatibleDC(screen);
    let shot = dib(screen, sw, sh);
    let out = dib(screen, w, h);
    let (Some((sb, sp)), Some((ob, op))) = (shot, out) else {
        for b in [shot, out].into_iter().flatten() {
            DeleteObject(b.0 as HGDIOBJ);
        }
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        return;
    };
    let old = SelectObject(dc, sb as HGDIOBJ);
    let ok = BitBlt(dc, 0, 0, sw, sh, screen, x - pad, y - pad, SRCCOPY) != 0;
    GdiFlush();
    ReleaseDC(std::ptr::null_mut(), screen);
    let t1 = t0.elapsed();
    if !ok {
        SelectObject(dc, old);
        DeleteObject(sb as HGDIOBJ);
        DeleteObject(ob as HGDIOBJ);
        DeleteDC(dc);
        return;
    }
    let px = render(std::slice::from_raw_parts(sp, (sw * sh) as usize), w, h, dpi, c, pad, super::windows_build() >= 22000, true);
    std::ptr::copy_nonoverlapping(px.as_ptr(), op, px.len());
    SelectObject(dc, ob as HGDIOBJ);
    DeleteObject(sb as HGDIOBJ);
    log(&format!("vidrio {w}x{h}: captura {:?}, total {:?}", t1, t0.elapsed()));
    let old = PANES.lock().ok().and_then(|mut g| g.get_or_insert_with(HashMap::new).insert(hwnd as isize, Pane { menu, x, y, w, h, dc: dc as isize, bmp: ob as isize, px }));
    if let Some(p) = old {
        drop_pane(p);
    }
}

fn rgb(c: u32) -> [f32; 3] {
    [((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32]
}

/// La media de cada bloque y tres pasadas de caja de 5×5 (casi una campana de Gauss, de unos 10 puntos), por franjas de
/// `band` filas y varios hilos. Cada pasada mira dos filas más allá, así que cada franja se calcula con seis de más por lado.
fn blurred(src: &[u32], sw: usize, sh: usize, band: usize) -> (Vec<[f32; 3]>, usize, usize) {
    let s = STEP as usize;
    let (bw, bh) = (sw.div_ceil(s), sh.div_ceil(s));
    let mut out = vec![[0f32; 3]; bw * bh];
    share(out.chunks_mut(band * bw).enumerate(), |(n, rows): (usize, &mut [[f32; 3]])| {
        let (y0, len) = (n * band, rows.len() / bw);
        let (from, to) = (y0.saturating_sub(6), (y0 + len + 6).min(bh));
        let a = smooth((from..to).flat_map(|y| (0..bw).map(move |x| block(src, sw, sh, x * s, y * s))).collect(), bw);
        rows.copy_from_slice(&a[(y0 - from) * bw..(y0 - from + len) * bw]);
    });
    (out, bw, bh)
}

fn block(src: &[u32], sw: usize, sh: usize, x: usize, y: usize) -> [f32; 3] {
    let (x1, y1) = ((x + STEP as usize).min(sw), (y + STEP as usize).min(sh));
    let (mut a, mut b, mut c) = (0, 0, 0);
    for y in y..y1 {
        for p in &src[y * sw + x..y * sw + x1] {
            (a, b, c) = (a + (p >> 16 & 255), b + (p >> 8 & 255), c + (p & 255));
        }
    }
    let n = 1.0 / ((x1 - x) * (y1 - y)) as f32;
    [a as f32 * n, b as f32 * n, c as f32 * n]
}

/// Las verticales también van por filas: recorrer la memoria en orden es lo que más se nota en los menús altos.
fn smooth(mut a: Vec<[f32; 3]>, bw: usize) -> Vec<[f32; 3]> {
    let bh = a.len() / bw;
    let mut b = a.clone();
    let mean = |p: [&[f32; 3]; 5]| -> [f32; 3] { std::array::from_fn(|i| (p[0][i] + p[1][i] + p[2][i] + p[3][i] + p[4][i]) * 0.2) };
    let near = |i: usize, n: usize| [i.saturating_sub(2), i.saturating_sub(1), i, (i + 1).min(n - 1), (i + 2).min(n - 1)];
    for _ in 0..3 {
        for (from, to) in a.chunks_exact(bw).zip(b.chunks_exact_mut(bw)) {
            for x in 0..bw {
                to[x] = mean(near(x, bw).map(|i| &from[i]));
            }
        }
        for (y, to) in a.chunks_exact_mut(bw).enumerate() {
            let rows = near(y, bh).map(|y| &b[y * bw..(y + 1) * bw]);
            for x in 0..bw {
                to[x] = mean(rows.map(|r| &r[x]));
            }
        }
    }
    a
}

/// `quick`: el centro, donde no hay curva ni filo, por el camino corto (da lo mismo; la prueba lo compara).
/// `cut`: el sistema ya recorta las esquinas del menú.
fn render(src: &[u32], w: i32, h: i32, dpi: f32, c: &Colors, pad: i32, cut: bool, quick: bool) -> Vec<u32> {
    let (sw, sh) = ((w + pad * 2) as usize, (h + pad * 2) as usize);
    // se adivina lo que hay debajo (luces y colores), sin que sus letras ensucien las del menú; por igual en todo el vidrio
    let (soft, bw, bh) = blurred(src, sw, sh, if quick { 48 } else { usize::MAX / sw });
    let at = |soft: &[[f32; 3]], x: f32, y: f32| -> [f32; 3] {
        let s = STEP as f32;
        let fx = ((x + pad as f32) / s - 0.5).clamp(0.0, bw as f32 - 1.001);
        let fy = ((y + pad as f32) / s - 0.5).clamp(0.0, bh as f32 - 1.001);
        let (ix, iy) = (fx as usize, fy as usize);
        let (tx, ty) = (fx - ix as f32, fy - iy as f32);
        let g = |x: usize, y: usize| soft[y.min(bh - 1) * bw + x.min(bw - 1)];
        let (a, b, d, e) = (g(ix, iy), g(ix + 1, iy), g(ix, iy + 1), g(ix + 1, iy + 1));
        std::array::from_fn(|i| (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (d[i] * (1.0 - tx) + e[i] * tx) * ty)
    };
    let lum = |v: [f32; 3]| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
    let p = bgr(c.popup);
    let p = [p[2], p[1], p[0]];
    let light = lum(p) > 128.0;
    // el color del vidrio es el del menú en el tema elegido: su brillo (`tl`) y lo que se aparta del gris. Con ese mismo
    // color detrás sale exacto; con otro, se le acerca un poco
    let tint = p.map(|q| q - lum(p));
    let (tl, rad, lens) = (lum(p), ((if cut { 8.0 } else { 16.0 }) * dpi).min(w.min(h) as f32 / 2.0), (30.0 * dpi).min(w.min(h) as f32 / 2.0));
    let room = if light { 32.0 } else { 22.0 };
    // cuánto queda del color de detrás: entero distrae al leer
    let color = if light { 0.36 } else { 0.22 };
    let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
    let raw = |x: i32, y: i32| rgb(src[((y + pad) * (w + pad * 2) + x + pad) as usize]);
    let mut out = vec![0u32; (w * h) as usize];
    let band = 24;
    // la curva de luz sin borde, ya calculada: casi todo el menú es centro
    let tone: Vec<f32> = (0..=1024).map(|i| tl + room * ((i as f32 / 4.0 - tl) * 0.72 / room).tanh()).collect();
    let grain = |x: i32, y: i32| (((x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663)).wrapping_mul(2654435761) >> 24) as f32 / 255.0;
    let pack = |v: [f32; 3], n: f32| ((v[0] + n) as u32).min(255) << 16 | ((v[1] + n) as u32).min(255) << 8 | ((v[2] + n) as u32).min(255);
    let flat = lens.max(rad).max(2.0 * dpi) + 1.0;
    let draw = |y0: i32, rows: &mut [u32]| {
        for (i, o) in rows.iter_mut().enumerate() {
            let (x, y) = (i as i32 % w, y0 + i as i32 / w);
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            if quick && px > flat && py > flat && px < w as f32 - flat && py < h as f32 - flat {
                let v = at(&soft, px, py);
                let l = lum(v);
                let (t, i) = (l * 4.0, (l * 4.0) as usize);
                let to = tone[i.min(1023)] + (tone[(i + 1).min(1024)] - tone[i.min(1023)]) * (t - i as f32);
                *o = pack(std::array::from_fn(|i| (to + tint[i] + (v[i] - l - tint[i]) * color).clamp(0.0, 255.0)), grain(x, y));
                continue;
            }
            // distancia al borde redondeado y hacia dónde mira
            let border = |rad: f32| {
                let (qx, qy) = ((px - hw).abs() - hw + rad, (py - hh).abs() - hh + rad);
                let (sx, sy) = ((px - hw).signum(), (py - hh).signum());
                if qx > 0.0 && qy > 0.0 {
                    let l = (qx * qx + qy * qy).sqrt().max(0.001);
                    (rad - l, sx * qx / l, sy * qy / l)
                } else if qx > qy {
                    (rad - qx, sx, 0.0)
                } else {
                    (rad - qy, 0.0, sy)
                }
            };
            let (d, nx, ny) = border(rad);
            // Windows 11 recorta el menú por esta misma curva (`cut`): el vidrio llega hasta el final y fuera no queda nada
            // pintado. En Windows 10 el menú es un rectángulo y la esquina se imita dejando lo que había detrás
            let edge = if cut { 1.0 } else { (d + 0.5).clamp(0.0, 1.0) };
            let d = d.max(0.0);
            // el vidrio se va curvando poco a poco hacia el canto (empieza de cero, sin escalón) y solo al final llega a
            // reflejar; cada color se dobla un poco distinto. Cada lado curva por su cuenta y en las esquinas se suman: si
            // mandara solo el más cercano, se vería un pliegue en diagonal
            let side = |p: f32, half: f32| (1.0 - (half - (p - half).abs()) / lens).clamp(0.0, 1.0).powf(3.2);
            let (bx, by) = (side(px, hw), side(py, hh));
            let (lx, ly) = (bx * (px - hw).signum(), by * (py - hh).signum());
            let bend = 1.0 - (1.0 - bx) * (1.0 - by);
            let v: [f32; 3] = if bend < 0.001 {
                at(&soft, px, py)
            } else {
                let f = |ch: usize, f: f32| {
                    let q = BEND * dpi * f;
                    at(&soft, px - lx * q, py - ly * q)[ch]
                };
                [f(0, 0.93), f(1, 1.0), f(2, 1.07)]
            };
            // la luz de detrás se comprime alrededor de la del vidrio (el texto se lee sobre cualquier cosa) y el color se queda
            let l = lum(v);
            let to = tl + room * ((l - tl) * (0.72 + 0.12 * bend) / room).tanh();
            let mut v: [f32; 3] = std::array::from_fn(|i| to + tint[i] + (v[i] - l - tint[i]) * (color + 0.2 * bend));
            // un filo de luz fino, más vivo arriba a la izquierda y enfrente
            let face = -(nx * 0.6 + ny * 0.8);
            let f2 = face.abs().powf(1.6) * if face > 0.0 { 1.0 } else { 0.62 };
            let line = (1.0 - (d - 0.55 * dpi).abs() / (0.7 * dpi)).max(0.0) * (0.13 + 0.5 * f2);
            // y un resplandor suave hacia dentro, también por lados
            let glow = bx * if lx < 0.0 { 0.44 } else { 0.27 } + by * if ly < 0.0 { 0.7 } else { 0.43 };
            let a = (line + 0.05 * glow.min(0.7)) * if light { 1.7 } else { 1.0 };
            v = v.map(|q| (q + (255.0 - q) * a.min(1.0)).clamp(0.0, 255.0));
            if edge < 1.0 {
                let b = raw(x, y);
                v = std::array::from_fn(|i| b[i] + (v[i] - b[i]) * edge);
            }
            // tramado mínimo, para que los degradados no hagan bandas
            *o = pack(v, grain(x, y));
        }
    };
    share(out.chunks_mut(band * w as usize).enumerate(), |(i, rows): (usize, &mut [u32])| draw((i * band) as i32, rows));
    out
}

/// Con qué ventana de menú se corresponde `hdc` y qué hay que sumar a sus coordenadas para llegar a la esquina de ella.
unsafe fn place(hdc: HDC, menu: isize, r: &RECT) -> Option<(isize, i32, i32)> {
    if let Some(p) = BUFFERED.get() {
        return Some(p);
    }
    let win = WindowFromDC(hdc) as isize;
    let g = PANES.lock().ok()?;
    let panes = g.as_ref()?;
    if let Some(p) = panes.get(&win) {
        let (mut o, mut q) = (POINT { x: 0, y: 0 }, [POINT { x: r.left, y: r.top }]);
        GetDCOrgEx(hdc, &mut o);
        LPtoDP(hdc, q.as_mut_ptr(), 1);
        return Some((win, o.x + q[0].x - p.x - r.left, o.y + q[0].y - p.y - r.top));
    }
    // una imagen en memoria: las coordenadas son las del área cliente
    let cur = PAINTING.with(|p| p.get());
    let win = panes.iter().find(|(_, p)| menu != 0 && p.menu == menu).map(|(k, _)| *k).or(panes.contains_key(&cur).then_some(cur))?;
    drop(g);
    let (ox, oy) = client_origin(win as HWND);
    if WHOLE_DC.get() == hdc as isize {
        // en una lista desplazada Windows da las coordenadas desde la primera opción y mueve el origen del DC
        let mut q = [POINT { x: r.left, y: r.top }];
        LPtoDP(hdc, q.as_mut_ptr(), 1);
        return Some((win, ox + q[0].x - r.left, oy + q[0].y - r.top));
    }
    Some((win, ox, oy))
}

thread_local! {
    /// el menú que está atendiendo un mensaje de dibujo
    pub static PAINTING: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    /// la imagen en memoria del área cliente entera que se está dibujando (`render_popup`)
    pub static WHOLE_DC: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    /// dibujando una fila en memoria (`buffered`): el sitio que le toca en su menú
    static BUFFERED: std::cell::Cell<Option<(isize, i32, i32)>> = const { std::cell::Cell::new(None) };
}

/// Mientras dura `draw`, las coordenadas son las de la ventana del menú entera. En una imagen en memoria no hay otra forma
/// de saberlo: se tomarían por las del área cliente y el fondo saldría corrido, con el marco de Windows asomando.
pub unsafe fn whole(hwnd: HWND, draw: impl FnOnce()) {
    let before = BUFFERED.replace(Some((hwnd as isize, 0, 0)));
    draw();
    BUFFERED.set(before);
}

/// Dibuja `r` en memoria y lo copia de una vez a `hdc`. Por partes (fondo, texto, iconos) se podía ver una fila a medias,
/// y cada icono tenía que leer de la pantalla lo que hay debajo, que es lento.
pub unsafe fn buffered(hdc: HDC, r: &RECT, menu: isize, draw: impl FnOnce(HDC)) {
    // ya es una imagen en memoria (el menú entero): no hace falta otra
    if BUFFERED.get().is_none() && WindowFromDC(hdc).is_null() {
        return draw(hdc);
    }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let mdc = CreateCompatibleDC(hdc);
    let bmp = if mdc.is_null() || w <= 0 || h <= 0 { None } else { dib(hdc, w, h) };
    let Some((bmp, _)) = bmp else {
        DeleteDC(mdc);
        return draw(hdc);
    };
    let old = SelectObject(mdc, bmp as HGDIOBJ);
    SetViewportOrgEx(mdc, -r.left, -r.top, std::ptr::null_mut());
    let before = BUFFERED.replace(place(hdc, menu, r));
    draw(mdc);
    BUFFERED.set(before);
    BitBlt(hdc, r.left, r.top, w, h, mdc, r.left, r.top, SRCCOPY);
    SelectObject(mdc, old);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(mdc);
}

/// Pinta el fondo en `r`. `false` si este menú no tiene vidrio.
pub unsafe fn fill(hdc: HDC, r: &RECT, menu: isize) -> bool {
    let Some((win, dx, dy)) = place(hdc, menu, r) else { return false };
    let g = PANES.lock().unwrap();
    let Some(p) = g.as_ref().and_then(|g| g.get(&win)) else { return false };
    BitBlt(hdc, r.left, r.top, r.right - r.left, r.bottom - r.top, p.dc as HDC, r.left + dx, r.top + dy, SRCCOPY) != 0
}

/// Una pastilla de vidrio del color `c` sobre lo que devuelva `under` (x, y desde la esquina de `r`).
unsafe fn pill(hdc: HDC, r: &RECT, c: u32, k: f32, dpi: f32, under: impl Fn(i32, i32) -> [f32; 3]) -> bool {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 {
        return false;
    }
    let mdc = CreateCompatibleDC(hdc);
    let Some((bmp, bits)) = dib(hdc, w, h) else {
        DeleteDC(mdc);
        return false;
    };
    let t = bgr(c);
    let t = [t[2], t[1], t[0]];
    let rad = (9.0 * dpi).min(h as f32 / 2.0);
    let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
    for (i, o) in std::slice::from_raw_parts_mut(bits, (w * h) as usize).iter_mut().enumerate() {
        let (x, y) = (i as i32 % w, i as i32 / w);
        let v = under(x, y);
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let (qx, qy) = ((fx - hw).abs() - hw + rad, (fy - hh).abs() - hh + rad);
        let d = rad - (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() - qx.max(qy).min(0.0);
        let inside = (d + 0.5).clamp(0.0, 1.0);
        // el canto se apaga de arriba abajo
        let rim = (1.0 - (d - 0.7).abs()).max(0.0) * (0.24 - 0.17 * fy / h as f32);
        let p: [f32; 3] = std::array::from_fn(|i| {
            let q = v[i] + (t[i] - v[i]) * k;
            v[i] + (q + (255.0 - q) * rim - v[i]) * inside
        });
        *o = (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
    }
    let old = SelectObject(mdc, bmp as HGDIOBJ);
    BitBlt(hdc, r.left, r.top, w, h, mdc, 0, 0, SRCCOPY);
    SelectObject(mdc, old);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(mdc);
    true
}

/// El color del texto rebajado hacia el del vidrio (`k` = cuánto queda del texto).
fn faded(c: &Colors, k: f32) -> u32 {
    let t = bgr(c.text);
    let p = bgr(c.popup);
    let base = if 0.0722 * p[0] + 0.7152 * p[1] + 0.2126 * p[2] > 128.0 { 215.0 } else { 45.0 };
    (0..3).fold(0, |a, i| a | ((base + (t[i] - base) * k) as u32) << (16 - 8 * i))
}

/// Los separadores.
pub fn line(c: &Colors) -> u32 {
    faded(c, 0.28)
}

/// Los atajos.
pub fn accel(c: &Colors) -> u32 {
    faded(c, 0.68)
}

/// Las opciones que no se pueden usar: el gris del tema se perdería en el vidrio claro.
pub fn disabled(c: &Colors) -> u32 {
    faded(c, 0.52)
}

/// La opción señalada.
pub unsafe fn hover(hdc: HDC, r: &RECT, menu: isize, c: &Colors, dpi: f32) -> bool {
    let Some((win, dx, dy)) = place(hdc, menu, r) else { return false };
    let g = PANES.lock().unwrap();
    let Some(p) = g.as_ref().and_then(|g| g.get(&win)) else { return false };
    pill(hdc, r, c.accent, 0.8, dpi, |x, y| {
        let (sx, sy) = ((r.left + dx + x).clamp(0, p.w - 1), (r.top + dy + y).clamp(0, p.h - 1));
        rgb(p.px[(sy * p.w + sx) as usize])
    })
}

/// El menú abierto o señalado en la barra.
/// `tone`: el fondo ya pintado de `r`, punto a punto, si la barra es de vidrio.
pub unsafe fn bar_item(hdc: HDC, r: &RECT, c: &Colors, dpi: f32, tone: Option<Vec<[f32; 3]>>) {
    if tone.is_none() {
        super::fill(hdc, r, c.bar);
    }
    let gap = (2.0 * dpi).round() as i32;
    let b = bgr(c.bar);
    let w = r.right - r.left;
    let under = |x: i32, y: i32| tone.as_ref().and_then(|t| t.get(((y + gap) * w + x + gap / 2) as usize)).copied().unwrap_or([b[2], b[1], b[0]]);
    let color = c.bar_hover;
    pill(hdc, &RECT { left: r.left + gap / 2, top: r.top + gap, right: r.right - gap / 2, bottom: r.bottom - gap }, color, 0.74, dpi, under);
}

/// El texto sobre la opción señalada: blanco o casi negro, según el acento.
pub fn on_accent(c: &Colors) -> u32 {
    let a = bgr(c.accent);
    if 0.0722 * a[0] + 0.7152 * a[1] + 0.2126 * a[2] > 165.0 { 0x201A18 } else { 0xFFFFFF }
}

/// Tamaños para los que están dibujados los iconos de Windows: en ellos los trazos caen en píxeles enteros.
const ICON_SIZES: [i32; 8] = [12, 16, 20, 24, 28, 32, 40, 48];
/// Cuántas veces más grande se dibuja antes de reducirlo.
const OVER: i32 = 8;

/// Cuánto cubre el icono cada píxel (0..1), en un cuadro de `size`. Se dibuja 8 veces más grande y se promedia:
/// así los bordes salen lisos, sin los ajustes a la rejilla que GDI hace con las letras pequeñas.
unsafe fn coverage(glyph: u16, size: i32) -> Option<Vec<f32>> {
    static ELEVEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // la de Windows 11, o la de Windows 10 (los mismos códigos, menos las estrellas de los efectos)
    let eleven = *ELEVEN.get_or_init(|| std::env::var_os("SystemRoot").is_some_and(|w| std::path::Path::new(&w).join("Fonts/SegoeIcons.ttf").exists()));
    let glyph = if glyph == 0xE794 && !eleven { 0xE790 } else { glyph };
    let big = size * OVER;
    let dc = CreateCompatibleDC(std::ptr::null_mut());
    let Some((bmp, bits)) = dib(dc, big, big) else {
        DeleteDC(dc);
        return None;
    };
    let face = wide(if eleven { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" });
    let font = CreateFontW(-big, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, ANTIALIASED_QUALITY as _, 0, face.as_ptr());
    let (old_bmp, old_font) = (SelectObject(dc, bmp as HGDIOBJ), SelectObject(dc, font as HGDIOBJ));
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, 0xFFFFFF);
    TextOutW(dc, 0, 0, &glyph, 1);
    GdiFlush();
    let px = std::slice::from_raw_parts(bits, (big * big) as usize);
    let out = (0..size * size)
        .map(|i| {
            let (x, y) = (i % size * OVER, i / size * OVER);
            let sum: u32 = (0..OVER * OVER).map(|j| px[((y + j / OVER) * big + x + j % OVER) as usize] & 255).sum();
            sum as f32 / (OVER * OVER * 255) as f32
        })
        .collect();
    SelectObject(dc, old_bmp);
    SelectObject(dc, old_font);
    DeleteObject(bmp as HGDIOBJ);
    DeleteObject(font as HGDIOBJ);
    DeleteDC(dc);
    Some(out)
}

/// Dibuja el icono centrado en `r`, con `side` píxeles de lado como mucho.
pub unsafe fn draw_icon(hdc: HDC, r: &RECT, glyph: u16, color: u32, side: i32) {
    static DRAWN: Mutex<Option<HashMap<(u16, i32), Vec<f32>>>> = Mutex::new(None);
    if RectVisible(hdc, r) == 0 {
        return;
    }
    let side = side.min(r.bottom - r.top - 2);
    let size = ICON_SIZES.into_iter().rev().find(|s| *s <= side).unwrap_or(ICON_SIZES[0]);
    let mut g = DRAWN.lock().unwrap();
    let g = g.get_or_insert_with(HashMap::new);
    if !g.contains_key(&(glyph, size)) {
        let Some(c) = coverage(glyph, size) else { return };
        g.insert((glyph, size), c);
    }
    let cov = &g[&(glyph, size)];
    let (x, y) = ((r.left + r.right - size) / 2, (r.top + r.bottom - size) / 2);
    // la misma imagen de trabajo para todos: crear una por icono era la mitad de lo que tardaba una lista larga
    thread_local!(static WORK: std::cell::Cell<(isize, isize)> = const { std::cell::Cell::new((0, 0)) });
    let side = ICON_SIZES[ICON_SIZES.len() - 1];
    if WORK.get().0 == 0 {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let Some((bmp, bits)) = dib(dc, side, side) else {
            DeleteDC(dc);
            return;
        };
        SelectObject(dc, bmp as HGDIOBJ);
        WORK.set((dc as isize, bits as isize));
    }
    let (mdc, bits) = (WORK.get().0 as HDC, WORK.get().1 as *mut u32);
    BitBlt(mdc, 0, 0, size, size, hdc, x, y, SRCCOPY);
    GdiFlush();
    let t = bgr(color);
    let t = [t[2], t[1], t[0]];
    // los trazos oscuros sobre claro se ven más finos de lo que son
    let bold = if t[1] < 128.0 { 0.86 } else { 0.90 };
    // la ✓ y la flecha son un solo trazo: con algo más de cuerpo
    let bold = if matches!(glyph, 0xE73E | 0xE76C) { bold * 0.6 } else { bold };
    let px = std::slice::from_raw_parts_mut(bits, (side * side) as usize);
    for (row, cov) in px.chunks_exact_mut(side as usize).zip(cov.chunks_exact(size as usize)) {
        for (p, k) in row.iter_mut().zip(cov).filter(|(_, k)| **k > 0.0) {
            let (v, k) = (rgb(*p), k.powf(bold));
            let o: [f32; 3] = std::array::from_fn(|i| v[i] + (t[i] - v[i]) * k + 0.5);
            *p = (o[0] as u32) << 16 | (o[1] as u32) << 8 | o[2] as u32;
        }
    }
    BitBlt(hdc, x, y, size, size, mdc, 0, 0, SRCCOPY);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_camino_corto_da_lo_mismo() {
        for (w, h, dpi) in [(445, 999, 1.25), (120, 40, 1.0), (300, 500, 2.0), (260, 34, 1.25), (70, 300, 1.5), (9, 9, 1.0)] {
            let (sw, sh) = (w + PAD * 2, h + PAD * 2);
            let src: Vec<u32> = (0..sw * sh).map(|i| {
                let (x, y) = ((i % sw) as u32, (i / sw) as u32);
                // degradados, franjas y ruido
                ((x * 3 + y) & 255) << 16 | (if (x / 40 + y / 25) % 2 == 0 { 230 } else { 12 }) << 8 | (x.wrapping_mul(2654435761).wrapping_add(y * 977) >> 24)
            }).collect();
            // lo mismo, con solo el margen que hace falta
            let pad = margin(w, h, dpi);
            let d = PAD - pad;
            let near: Vec<u32> = (d..sh - d).flat_map(|y| (d..sw - d).map(move |x| (y * sw + x) as usize)).map(|i| src[i]).collect();
            for popup in [0x00241717, 0x00F0F0F0] {
                let c = Colors { popup, ..unsafe { std::mem::zeroed() } };
                let t = std::time::Instant::now();
                let round = w % 2 == 0;
                let a = render(&near, w, h, dpi, &c, pad, round, true);
                let ta = t.elapsed();
                let b = render(&src, w, h, dpi, &c, PAD, round, false);
                let worst = a.iter().zip(&b).flat_map(|(a, b)| [16, 8, 0].map(|k| ((a >> k & 255) as i32 - (b >> k & 255) as i32).abs())).max().unwrap();
                println!("VIDRIO {w}x{h}: diferencia máxima {worst}, corto {ta:?}, largo {:?}", t.elapsed() - ta);
                assert!(worst <= 1);
            }
        }
    }

    /// Cuánto tarda cada parte con un menú como «Effect». Lo capturado no se guarda ni se mira.
    #[test]
    #[ignore]
    fn tiempos() {
        unsafe {
            let c = Colors { popup: 0x00241717, ..std::mem::zeroed() };
            for pad in [64, 8] {
                let (w, h) = (445 + pad * 2, 999 + pad * 2);
                let mut v: [Vec<f32>; 4] = Default::default();
                for _ in 0..15 {
                    let t = std::time::Instant::now();
                    let ms = |t: std::time::Instant| t.elapsed().as_secs_f32() * 1000.0;
                    let screen = GetDC(std::ptr::null_mut());
                    let dc = CreateCompatibleDC(screen);
                    let (b, p) = dib(screen, w, h).unwrap();
                    let old = SelectObject(dc, b as HGDIOBJ);
                    v[0].push(ms(t));
                    let t = std::time::Instant::now();
                    BitBlt(dc, 0, 0, w, h, screen, 200, 20, SRCCOPY);
                    GdiFlush();
                    v[1].push(ms(t));
                    let src = std::slice::from_raw_parts(p, (w * h) as usize);
                    let t = std::time::Instant::now();
                    std::hint::black_box(blurred(src, w as usize, h as usize, 48));
                    v[2].push(ms(t));
                    {
                        let t = std::time::Instant::now();
                        std::hint::black_box(render(src, 445, 999, 1.25, &c, pad, true, true));
                        v[3].push(ms(t));
                    }
                    SelectObject(dc, old);
                    DeleteObject(b as HGDIOBJ);
                    DeleteDC(dc);
                    ReleaseDC(std::ptr::null_mut(), screen);
                    std::thread::sleep(std::time::Duration::from_millis(37));
                }
                for (n, x) in ["preparar", "captura", "desenfoque", "dibujo entero"].iter().zip(&mut v) {
                    x.sort_by(f32::total_cmp);
                    if !x.is_empty() {
                        println!("TIEMPO margen {pad} {n}: mediana {:.1} ms (de {:.1} a {:.1})", x[x.len() / 2], x[0], x[x.len() - 1]);
                    }
                }
            }
        }
    }
}
