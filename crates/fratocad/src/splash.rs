//! A short-lived native window, independent of the graphics device it waits for.
use std::sync::mpsc::{self, Sender, TryRecvError};

use resvg::{tiny_skia, usvg};
use winsafe::{self as w, co, gui, prelude::*};

/// Dropping the sender also dismisses the window on a failed launch.
pub fn start() -> Sender<()> {
    let (until_ready, ready) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("splash".into())
        .spawn(move || {
            if let Err(error) = show(ready) {
                eprintln!("fratocad: splash: {error}");
            }
        });
    until_ready
}

fn show(ready: mpsc::Receiver<()>) -> w::AnyResult<()> {
    let svg = usvg::Tree::from_str(
        include_str!("../assets/splash.svg"),
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )?;
    let (width, height) = gui::dpi(600, 336);
    let mut image = tiny_skia::Pixmap::new(width.try_into()?, height.try_into()?)
        .ok_or("invalid splash size")?;
    let scale = image.width() as f32 / svg.size().width();
    resvg::render(
        &svg,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut image.as_mut(),
    );
    // GDI takes four bytes per pixel, blue first. The artwork is opaque.
    for pixel in image.data_mut().as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let size = w::SIZE::with(width, height);
    let bitmap = w::HBITMAP::CreateBitmap(size, 1, 32, image.data_mut().as_mut_ptr())?;
    if ready.try_recv() != Err(TryRecvError::Empty) {
        return Ok(());
    }
    let window = gui::WindowMain::new(gui::WindowMainOpts {
        title: "FratoCAD",
        size: (width, height),
        style: co::WS::POPUP,
        class_bg_brush: gui::Brush::None,
        ex_style: co::WS_EX::TOOLWINDOW | co::WS_EX::NOACTIVATE,
        ..Default::default()
    });
    let view = window.clone();
    window.on().wm_create(move |_| {
        view.hwnd().SetTimer(1, 32, None)?;
        Ok(0)
    });
    let view = window.clone();
    window.on().wm_timer(1, move || {
        if ready.try_recv() != Err(TryRecvError::Empty) {
            view.hwnd().DestroyWindow()?;
        }
        Ok(())
    });
    let view = window.clone();
    window.on().wm_paint(move || {
        let dc = view.hwnd().BeginPaint()?;
        let source = dc.CreateCompatibleDC()?;
        let _selected = source.SelectObject(&*bitmap)?;
        dc.BitBlt(
            w::POINT::default(),
            size,
            &source,
            w::POINT::default(),
            co::ROP::SRCCOPY,
        )?;
        Ok(())
    });
    window.run_main(Some(co::SW::SHOWNOACTIVATE))?;
    Ok(())
}
