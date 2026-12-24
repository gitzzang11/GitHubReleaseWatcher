//! Everything the watcher decides without touching Windows: stored data, GitHub answers, when to
//! notify, and which update may be installed.

pub mod address;
pub mod browsers;
pub mod github;
pub mod http;
pub mod installed;
pub mod model;
pub mod notes;
pub mod releases;
pub mod self_update;
pub mod store;
pub mod text;

/// Tags, addresses and ids are compared without regard to case.
pub fn same(left: &str, right: &str) -> bool {
    left == right || left.to_uppercase() == right.to_uppercase()
}
