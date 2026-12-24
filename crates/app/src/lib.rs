pub mod controller;
#[cfg(test)]
mod controller_tests;
pub mod identity;
pub mod logger;
pub mod ui;
pub mod win;

#[allow(clippy::all)]
mod generated {
    slint::include_modules!();
}
pub use generated::*;
