//! The facts contract of nonio, and the pure functions over facts that the checker relies on.
//!
//! Extraction backends (oxc, `code2graph`, tree-sitter) live elsewhere and implement [`Extractor`]; the checker
//! knows only this crate (D12).

mod contract;
mod fetches;
mod glob;
mod links;
mod settle;

pub use contract::*;
pub use fetches::{
    client_sites, find_fetch_sites, gateway_target, is_loopback, match_route, site_route, unique_route, url_host,
    url_path, wrapper_called, FetchSite, MatchConfidence, Options, SourceFile, Through, UNKNOWN_METHOD,
};
pub use glob::matches_any;
pub use links::{compose_service_at, service_links, url_service_host, ServiceLink};
pub use settle::{settle_calls, symbol_names};

/// Collapse whitespace runs, so formatting-only differences compare equal.
pub fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn squash_collapses_whitespace() {
        assert_eq!(super::squash("  a \t b\n c  "), "a b c");
    }
}
