use std::{
    cell::Cell,
    io,
    rc::Rc,
    time::{Duration, Instant},
};

use dpi::PhysicalSize;
use servo::{
    DeviceIntPoint, DeviceIntRect, RenderingContext, ServoBuilder, SoftwareRenderingContext,
    WebView, WebViewBuilder, WebViewDelegate,
};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode};

slint::slint! {
    export component Preview inherits Window {
        title: "ROUTE Browser — Servo preview";
        width: 640px;
        height: 360px;
        in property <image> frame;
        Image { source: root.frame; width: 100%; height: 100%; image-fit: contain; }
    }
}

#[derive(Default)]
struct FrameReady(Cell<bool>);

impl WebViewDelegate for FrameReady {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.0.set(true);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().skip(1).any(|arg| arg == "--smoke");
    let received_frame = Rc::new(Cell::new(false));
    let frame_seen = received_frame.clone();
    let deadline = Instant::now() + Duration::from_secs(30);
    let preview = Preview::new()?;
    let size = PhysicalSize::new(640, 360);
    let context = Rc::new(
        SoftwareRenderingContext::new(size)
            .map_err(|error| io::Error::other(format!("{error:?}")))?,
    );
    let servo = ServoBuilder::default().build();
    let ready = Rc::new(FrameReady::default());
    let webview = WebViewBuilder::new(&servo, context.clone())
        .url(url::Url::parse("data:text/html,<body style='background:navy;color:white'><h1>Servo rendered this page</h1></body>")?)
        .delegate(ready.clone())
        .build();
    webview.show();

    let timer = Timer::default();
    let window = preview.as_weak();
    timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
        if smoke && Instant::now() >= deadline {
            let _ = slint::quit_event_loop();
            return;
        }

        servo.spin_event_loop();
        if !ready.0.replace(false) {
            return;
        }

        webview.paint();
        let bounds = DeviceIntRect::new(DeviceIntPoint::origin(), DeviceIntPoint::new(640, 360));
        if let (Some(preview), Some(frame)) = (window.upgrade(), context.read_to_image(bounds)) {
            let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                frame.as_raw(),
                frame.width(),
                frame.height(),
            );
            let navy_background = frame
                .get_pixel_checked(630, 350)
                .is_some_and(|pixel| pixel.0 == [0, 0, 128, 255]);
            preview.set_frame(Image::from_rgba8(buffer));
            if smoke && navy_background && !frame_seen.replace(true) {
                // Leave time for the Slint backend to present the assigned image.
                Timer::single_shot(Duration::from_millis(150), || {
                    let _ = slint::quit_event_loop();
                });
            }
        }
    });
    let result = preview.run();
    timer.stop();
    result?;
    if smoke && !received_frame.get() {
        return Err(io::Error::other("Servo did not deliver the expected HTML frame").into());
    }
    Ok(())
}
