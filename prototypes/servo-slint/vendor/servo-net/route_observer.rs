/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use content_security_policy::Destination;
use net_traits::NetworkError;
use net_traits::request::Request;
use net_traits::response::Response;
use servo_base::id::WebViewId;

pub struct CompletedFetch {
    pub tab: WebViewId,
    pub method: String,
    pub origin: String,
    pub page: bool,
    pub status: Option<u16>,
    pub elapsed: Duration,
}

type Observer = dyn Fn(&Request, &Response, Instant) + Send + Sync;
static OBSERVER: OnceLock<Box<Observer>> = OnceLock::new();

pub fn install(
    capturing: impl Fn() -> bool + Send + Sync + 'static,
    send: impl Fn(CompletedFetch) + Send + Sync + 'static,
) -> bool {
    OBSERVER
        .set(Box::new(move |request, response, started| {
            if !capturing()
                || matches!(
                    response.get_network_error(),
                    Some(NetworkError::LoadCancelled)
                )
            {
                return;
            }
            let Some(tab) = request.target_webview_id else {
                return;
            };
            let url = request.current_url();
            if !matches!(url.scheme(), "http" | "https") {
                return;
            }
            let status = (!response.is_network_error())
                .then(|| response.actual_response().status.try_code())
                .flatten()
                .map(|code| code.as_u16());
            send(CompletedFetch {
                tab,
                method: request.method.as_str().chars().take(16).collect(),
                origin: url.as_url().origin().ascii_serialization(),
                page: matches!(request.destination, Destination::Document),
                status,
                elapsed: started.elapsed(),
            });
        }))
        .is_ok()
}

pub(crate) fn report(request: &Request, response: &Response, started: Instant) {
    if let Some(observer) = OBSERVER.get() {
        observer(request, response, started);
    }
}
