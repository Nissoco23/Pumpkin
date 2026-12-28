use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Pictures that hang in the world as map art, without any item frames in the world itself.
///
/// The format is described in `pumpkin-core/src/server/screens.rs`.
#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
pub struct ScreensConfig {
    /// The file that lists the screens. It is read again when it changes. Unset turns screens off.
    pub layout: Option<PathBuf>,
    /// The folder with the pictures.
    pub pictures: PathBuf,
}
