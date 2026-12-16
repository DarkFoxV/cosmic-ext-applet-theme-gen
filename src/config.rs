use cosmic::cosmic_config::{self, cosmic_config_derive::CosmicConfigEntry, CosmicConfigEntry};

#[derive(Debug, Clone, CosmicConfigEntry, PartialEq)]
#[version = 2]
pub struct Config {
    pub enabled: bool,
    /// Wallpaper path the generated theme was last applied to.
    pub wallpaper: String,
    pub contrast: f32,
    pub vibrancy: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            wallpaper: String::new(),
            contrast: 0.5,
            vibrancy: 0.5,
        }
    }
}
