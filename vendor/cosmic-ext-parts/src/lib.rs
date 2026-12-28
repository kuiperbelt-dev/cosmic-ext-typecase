//! Interface parts shared by a family of COSMIC apps.
//!
//! The crate has no text of its own: every word comes from the app. It builds with the app's own libcosmic, which the
//! app names in its `[workspace.dependencies]`.

pub mod drawer;
pub mod empty;
pub mod feedback;
pub mod list_head;
pub mod menus;
pub mod named;
pub mod search;
pub mod sidebar;
pub use cosmic_ext_new_id as new_id;
