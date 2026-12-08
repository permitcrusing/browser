/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use net_traits::pub_domains::is_same_site;
use net_traits::request::{Destination, Origin, Request, RequestMode};

use parking_lot::RwLock;
use servo_base::id::WebViewId;
use servo_url::ImmutableOrigin;
use url::Url;

static TOP_LEVEL_ORIGINS: LazyLock<RwLock<HashMap<WebViewId, ImmutableOrigin>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));
static RESTRICT_COOKIES: AtomicBool = AtomicBool::new(false);
static REQUIRE_PROXY: AtomicBool = AtomicBool::new(false);

pub fn update_top_level_origin(tab: WebViewId, url: Option<&Url>) {
    let mut origins = TOP_LEVEL_ORIGINS.write();
    if let Some(url) = url.filter(|url| matches!(url.scheme(), "http" | "https")) {
        origins.insert(tab, ImmutableOrigin::new(url));
    } else {
        origins.remove(&tab);
    }
}

pub fn set_restrict_network_cookies(enabled: bool) {
    RESTRICT_COOKIES.store(enabled, Ordering::Release);
}

pub fn set_require_proxy_connector(enabled: bool) {
    REQUIRE_PROXY.store(enabled, Ordering::Release);
}

pub(crate) fn require_proxy_connector() -> bool {
    REQUIRE_PROXY.load(Ordering::Acquire)
}

pub(crate) fn permits_network_cookies(request: &Request) -> bool {
    if !RESTRICT_COOKIES.load(Ordering::Acquire) {
        return true;
    }

    // Top-level navigation can establish a first-party session.
    if request.mode == RequestMode::Navigate && request.destination == Destination::Document {
        return true;
    }

    // Servo 0.8 does not populate the top-level site in the network partition key.
    // A worker can report itself as non-nested, so also check the committed tab site.
    let (Some(tab), Some(client)) = (request.target_webview_id, request.client.as_ref()) else {
        return false;
    };
    let Origin::Origin(origin) = &client.origin else {
        return false;
    };
    !client.is_nested_browsing_context
        && origin.is_tuple()
        && is_same_site(origin, &request.current_url().origin())
        && TOP_LEVEL_ORIGINS
            .read()
            .get(&tab)
            .is_some_and(|site| is_same_site(origin, site))
}
