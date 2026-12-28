//! `--render CARPETA`: una imagen de cada pantalla, sin abrir la ventana ni tocar nada. Solo en el ensayo.

use crate::scene::{Act, Mode, Phase, Scene};
use windows::core::{Interface, Result, HSTRING};
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

fn save(s: &mut Scene, file: &str) -> Result<()> {
    const K: f32 = 1.5;
    let (w, h) = s.size();
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bmp = wic.CreateBitmap((w * K) as u32, (h * K) as u32, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0 * K,
            dpiY: 96.0 * K,
            ..Default::default()
        };
        let rt = s.d2d().CreateWicBitmapRenderTarget(&bmp, &props)?;
        s.forget();
        rt.BeginDraw();
        s.paint(&rt.cast()?)?;
        rt.EndDraw(None, None)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
        let enc = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.unwrap();
        frame.Initialize(None)?;
        frame.WriteSource(&bmp, std::ptr::null())?;
        frame.Commit()?;
        enc.Commit()
    }
}

fn run(s: &mut Scene, secs: f32) {
    for _ in 0..(secs * 60.0) as u32 {
        s.tick(1.0 / 60.0);
    }
}

pub fn all(dir: &str) -> Result<()> {
    let _ = std::fs::create_dir_all(dir);
    for es in [false, true] {
        let l = if es { "es" } else { "en" };
        let shot = |s: &mut Scene, name: &str| save(s, &format!("{dir}/{l}-{name}.png"));
        let new = |mode, from| {
            let mut s = Scene::new(mode)?;
            s.pretend(es, from);
            Ok::<_, windows::core::Error>(s)
        };
        let mut s = new(Mode::Install, None)?;
        shot(&mut s, "01-home")?;
        s.focus = Some(Act::Main);
        shot(&mut s, "02-focus")?;
        s.start();
        run(&mut s, 0.35);
        shot(&mut s, "03-drop")?;
        s.report(0.15, if es { "Copiando AeTint.exe…" } else { "Copying AeTint.exe…" }, None);
        run(&mut s, 0.5);
        shot(&mut s, "04-splash")?;
        s.report(0.62, if es { "Registrando el desinstalador…" } else { "Registering the uninstaller…" }, None);
        run(&mut s, 1.2);
        shot(&mut s, "05-working")?;
        s.report(1.0, "", Some(Ok(String::new())));
        run(&mut s, 3.0);
        assert_eq!(s.phase, Phase::Done);
        shot(&mut s, "06-done")?;

        let mut s = new(Mode::Install, Some("0.4.8"))?;
        shot(&mut s, "07-again")?;
        s.start();
        run(&mut s, 0.7);
        s.report(0.3, "", Some(Err(if es { "aetint_menu.dll está en uso. Cierra los programas de Adobe y vuelve a intentarlo." } else { "aetint_menu.dll is in use. Close your Adobe apps and try again." }.into())));
        run(&mut s, 3.0);
        shot(&mut s, "08-failed")?;

        let mut s = new(Mode::Update, Some("0.4.8"))?;
        s.start();
        s.report(0.15, "", None);
        run(&mut s, 0.25);
        shot(&mut s, "09-update")?;
        s.report(0.62, if es { "Registrando el desinstalador…" } else { "Registering the uninstaller…" }, None);
        run(&mut s, 1.0);
        shot(&mut s, "10-update")?;
        s.report(1.0, "", Some(Ok(String::new())));
        run(&mut s, 1.05);
        shot(&mut s, "11-green")?;
        run(&mut s, 1.5);
        shot(&mut s, "11-updated")?;

        let mut s = new(Mode::Uninstall, None)?;
        shot(&mut s, "12-uninstall")?;
        s.toggle(0);
        s.toggle(1);
        shot(&mut s, "13-keep")?;
        s.start();
        s.report(0.45, if es { "Cerrando AeTint…" } else { "Closing AeTint…" }, None);
        run(&mut s, 1.2);
        shot(&mut s, "14-removing")?;
        let long = if es {
            "No se pudieron restaurar los colores de Adobe. Cierra sus programas, acepta el permiso de administrador y reintenta, o desmarca esa opción."
        } else {
            "Adobe's colours couldn't be restored. Close your Adobe apps (and accept the administrator prompt) and try again, or untick that option."
        };
        s.report(0.15, "", Some(Err(long.into())));
        run(&mut s, 0.35);
        shot(&mut s, "15-red")?;
        run(&mut s, 3.0);
        shot(&mut s, "15-stuck")?;
        s.start();
        s.report(1.0, "", Some(Ok(if es { "Tus programas de Adobe vuelven a tener sus colores originales." } else { "Your Adobe apps are back to their original colours." }.into())));
        run(&mut s, 3.0);
        assert_eq!(s.phase, Phase::Done);
        shot(&mut s, "16-gone")?;
    }
    Ok(())
}
