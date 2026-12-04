#![forbid(unsafe_code)]

//! Egress decisions for a profile. This crate does not open sockets.

/// Configured egress mode, chosen independently for each profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EgressMode {
    Direct,
    ProxyRequired,
}

/// State reported by the network broker for this profile's configured proxy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProxyState {
    Ready,
    Unavailable,
}

/// The only route the caller may use for this request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EgressDecision {
    Direct,
    Proxy,
    Block,
}

/// A proxy failure must never authorize direct egress.
pub const fn decide_egress(mode: EgressMode, proxy: ProxyState) -> EgressDecision {
    match (mode, proxy) {
        (EgressMode::Direct, _) => EgressDecision::Direct,
        (EgressMode::ProxyRequired, ProxyState::Ready) => EgressDecision::Proxy,
        (EgressMode::ProxyRequired, ProxyState::Unavailable) => EgressDecision::Block,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_mode_is_explicit() {
        for state in [ProxyState::Ready, ProxyState::Unavailable] {
            assert_eq!(
                decide_egress(EgressMode::Direct, state),
                EgressDecision::Direct
            );
        }
    }

    #[test]
    fn required_proxy_blocks_when_unavailable() {
        assert_eq!(
            decide_egress(EgressMode::ProxyRequired, ProxyState::Unavailable),
            EgressDecision::Block
        );
    }

    #[test]
    fn required_proxy_only_authorizes_proxy_egress() {
        assert_eq!(
            decide_egress(EgressMode::ProxyRequired, ProxyState::Ready),
            EgressDecision::Proxy
        );
    }
}
