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
    import { Button, LineEdit } from "std-widgets.slint";
    export component Preview inherits Window {
        title: "ROUTE Browser — Servo preview";
        width: 640px;
        height: 360px;
        in property <image> frame;
        in-out property <string> address;
        in-out property <string> navigation-error;
        in property <bool> can-go-back;
        in property <bool> can-go-forward;
        callback navigate(string);
        callback go-back();
        callback go-forward();
        callback reload();

        VerticalLayout {
            HorizontalLayout {
                padding: 8px;
                spacing: 8px;
                Button {
                    text: "Back";
                    enabled: root.can-go-back;
                    clicked => { root.go-back(); }
                }
                Button {
                    text: "Forward";
                    enabled: root.can-go-forward;
                    clicked => { root.go-forward(); }
                }
                Button {
                    text: "Reload";
                    clicked => { root.reload(); }
                }
                LineEdit {
                    horizontal-stretch: 1;
                    text <=> root.address;
                    placeholder-text: "https://example.com";
                    accepted => { root.navigate(self.text); }
                }
                Button {
                    text: "Go";
                    clicked => { root.navigate(root.address); }
                }
            }
            if root.navigation-error != "": Text {
                text: root.navigation-error;
            }
            Image {
                vertical-stretch: 1;
                source: root.frame;
                image-fit: contain;
            }
        }
    }
}

struct FrameReady {
    dirty: Cell<bool>,
    navigation_smoke: bool,
    smoke_reload: Cell<bool>,
    preview: slint::Weak<Preview>,
}

impl WebViewDelegate for FrameReady {
    fn notify_url_changed(&self, _: WebView, url: url::Url) {
        if let Some(preview) = self.preview.upgrade() {
            let address = if web_address(url.as_str()).is_some() {
                url.as_str()
            } else {
                ""
            };
            preview.set_address(address.into());
            preview.set_navigation_error("".into());
        }
    }

    fn notify_history_changed(&self, webview: WebView, _: Vec<url::Url>, _: usize) {
        if let Some(preview) = self.preview.upgrade() {
            preview.set_can_go_back(webview.can_go_back());
            preview.set_can_go_forward(webview.can_go_forward());
        }
    }

    fn load_web_resource(&self, _: WebView, load: servo::WebResourceLoad) {
        let request = load.request();
        if self.navigation_smoke
            && request.is_for_main_frame
            && request.url.as_str() == SMOKE_ADDRESS
        {
            let url = url::Url::parse(SMOKE_ADDRESS).expect("constant test URL");
            let mut headers = http::HeaderMap::new();
            headers.insert(
                http::header::CONTENT_TYPE,
                http::HeaderValue::from_static("text/html"),
            );
            let response = embedder_traits::WebResourceResponse::new(url).headers(headers);
            let mut intercepted = load.intercept(response);
            let color = if self.smoke_reload.get() {
                "orange"
            } else {
                "green"
            };
            let html =
                format!("<!doctype html><body style='background:{color}'>Navigation test</body>");
            intercepted.send_body_data(html.into_bytes());
            intercepted.finish();
        }
    }
    fn notify_new_frame_ready(&self, _: WebView) {
        self.dirty.set(true);
    }
}

#[derive(Debug)]
enum SmokeStep {
    Start,
    Destination,
    Back,
    Forward,
    Reload,
    Complete,
}

const SMOKE_ADDRESS: &str = "https://route.invalid/smoke";
const START_PAGE: &str = "data:text/html,<body%20style='background:navy;color:white'><h1>Servo%20rendered%20this%20page</h1></body>";

fn web_address(input: &str) -> Option<url::Url> {
    let url = url::Url::parse(input.trim()).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let argument = std::env::args().nth(1);
    let navigation_smoke = argument.as_deref() == Some("--smoke-navigation");
    let smoke = match argument.as_deref() {
        Some("--smoke" | "--smoke-navigation") => true,
        None => false,
        Some(_) => return Err(io::Error::other("Unrecognized argument").into()),
    };
    let received_frame = Rc::new(Cell::new(None));
    let frame_seen = received_frame.clone();
    let deadline = Instant::now() + Duration::from_secs(30);
    let preview = Preview::new()?;
    let size = PhysicalSize::new(640, 360);
    let context = Rc::new(
        SoftwareRenderingContext::new(size)
            .map_err(|error| io::Error::other(format!("{error:?}")))?,
    );
    let servo = ServoBuilder::default().build();
    let ready = Rc::new(FrameReady {
        dirty: Cell::new(false),
        navigation_smoke,
        smoke_reload: Cell::new(false),
        preview: preview.as_weak(),
    });
    let webview = WebViewBuilder::new(&servo, context.clone())
        .url(url::Url::parse(START_PAGE)?)
        .delegate(ready.clone())
        .build();
    webview.show();

    let navigation_view = webview.clone();
    let navigation_window = preview.as_weak();
    preview.on_navigate(move |address| {
        let Some(window) = navigation_window.upgrade() else {
            return;
        };
        let Some(url) = web_address(address.as_str()) else {
            window.set_navigation_error("Enter a full HTTP or HTTPS address.".into());
            return;
        };
        window.set_navigation_error("".into());
        navigation_view.load(url);
    });

    let back_view = webview.clone();
    preview.on_go_back(move || {
        if back_view.can_go_back() {
            back_view.go_back(1);
        }
    });
    let forward_view = webview.clone();
    preview.on_go_forward(move || {
        if forward_view.can_go_forward() {
            forward_view.go_forward(1);
        }
    });
    let reload_view = webview.clone();
    preview.on_reload(move || reload_view.reload());

    let mut smoke_step = SmokeStep::Start;

    let timer = Timer::default();
    let window = preview.as_weak();
    timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
        if smoke && Instant::now() >= deadline {
            eprintln!("Smoke test timed out waiting for {smoke_step:?}");
            let _ = slint::quit_event_loop();
            return;
        }

        servo.spin_event_loop();
        if !ready.dirty.replace(false) {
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
            let pixel = frame.get_pixel_checked(630, 350).map(|p| p.0);
            preview.set_frame(Image::from_rgba8(buffer));
            if !smoke {
                return;
            }

            let back = preview.get_can_go_back();
            let forward = preview.get_can_go_forward();
            let address = preview.get_address();
            let start_page = pixel == Some([0, 0, 128, 255]) && address.is_empty();
            let destination = pixel == Some([0, 128, 0, 255]) && address == SMOKE_ADDRESS;
            smoke_step = match smoke_step {
                SmokeStep::Start if start_page && navigation_smoke => {
                    preview.invoke_navigate(SMOKE_ADDRESS.into());
                    SmokeStep::Destination
                }
                SmokeStep::Start if start_page => SmokeStep::Complete,
                SmokeStep::Destination if destination && back && !forward => {
                    preview.invoke_go_back();
                    SmokeStep::Back
                }
                SmokeStep::Back if start_page && !back && forward => {
                    preview.invoke_go_forward();
                    SmokeStep::Forward
                }
                SmokeStep::Forward if destination && back && !forward => {
                    ready.smoke_reload.set(true);
                    preview.invoke_reload();
                    SmokeStep::Reload
                }
                SmokeStep::Reload
                    if pixel == Some([255, 165, 0, 255]) && address == SMOKE_ADDRESS =>
                {
                    SmokeStep::Complete
                }
                _ => return,
            };
            if matches!(smoke_step, SmokeStep::Complete) {
                frame_seen.set(Some(()));
                Timer::single_shot(Duration::from_millis(150), || {
                    let _ = slint::quit_event_loop();
                });
            }
        }
    });
    let result = preview.run();
    timer.stop();
    result?;
    if smoke && received_frame.get().is_none() {
        return Err(io::Error::other("Servo did not deliver the expected HTML frame").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::web_address;

    #[test]
    fn accepts_http_and_https_addresses() {
        let url = web_address("  https://example.com/a  ").unwrap();
        assert_eq!(url.as_str(), "https://example.com/a");
        assert!(web_address("http://127.0.0.1:8080/").is_some());
    }

    #[test]
    fn rejects_non_web_addresses_and_credentials() {
        for input in [
            "",
            "example.com",
            "file:///test",
            "javascript:alert(1)",
            "data:text/html,test",
            "https://user:password@example.com/",
        ] {
            assert!(web_address(input).is_none(), "{input}");
        }
    }
}
