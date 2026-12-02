// What the windows of Sterenn OS's apps share (crate sterenn_apps): the tours
// (main.rs), Sterenn OS Tools (tools.rs) and Parental controls (parental.rs).
// Compiled once for the three programs, each of which uses its part: the
// error card, the look, what is read from and written to the system, the
// lists of apps and developer tools.
//
// What needs no window comes from sterenn_core (core.rs) and is handed on
// here, so that a module is reached the same way from everywhere:
// crate::i18n in this crate, and in a program that imports it at its root.

pub use sterenn_core::{
    i18n, network, parental_apps, parental_days, parental_rules, parental_sites, process, units,
};

pub mod apps;
pub mod devtools;
pub mod display_size;
pub mod edition;
pub mod failure;
pub mod hardware;
pub mod layout;
pub mod style;
pub mod system;
pub mod toggle;
