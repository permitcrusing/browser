/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::sync::atomic::{AtomicBool, Ordering};

use net_traits::pub_domains::is_same_site;
use net_traits::request::{Destination, Origin, Request, RequestMode};

static RESTRICT_COOKIES: AtomicBool = AtomicBool::new(false);
static REQUIRE_PROXY: AtomicBool = AtomicBool::new(false);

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
    // Unknown or nested clients cannot establish first-party status here.
    request.client.as_ref().is_some_and(|client| {
        !client.is_nested_browsing_context
            && matches!(&client.origin, Origin::Origin(origin)
                if origin.is_tuple() && is_same_site(origin, &request.current_url().origin()))
    })
}
