//! What the desktop app and the command line share: settings, the list of model
//! providers, and the agent built from them.

pub mod keys;
pub mod pace;
pub mod provider;
pub mod settings;

pub use provider::{Protocol, Provider};
pub use settings::Settings;
