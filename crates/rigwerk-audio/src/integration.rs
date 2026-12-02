//! Tests that drive a `PathControls` through the plugin chain.

#[path = "integration/chain/tests.rs"]
pub mod chain;
#[path = "integration/clap_path/tests.rs"]
pub mod clap_path;
#[path = "integration/controller/tests.rs"]
pub mod controller;
