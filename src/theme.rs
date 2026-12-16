use cosmic::cosmic_config::{Config, ConfigGet, ConfigSet, CosmicConfigEntry};
use cosmic::cosmic_theme::palette::{ClampAssign, FromColor, IntoColor, Oklcha, Srgb, Srgba};
use cosmic::cosmic_theme::{
    CosmicPalette, Theme, ThemeBuilder, DARK_THEME_BUILDER_ID, DARK_THEME_ID,
    LIGHT_THEME_BUILDER_ID, LIGHT_THEME_ID,
};
use image::RgbImage;
use std::path::{Path, PathBuf};

const CLUSTERS: usize = 5;

#[derive(Debug, Clone)]
pub struct Palette {
    pub colors: Vec<Srgb<f32>>,
    pub accent: Srgb<f32>,
}

fn background_path() -> Option<PathBuf> {
    let ctx = cosmic_bg_config::context().ok()?;
    let mut entry = ctx.default_background();
    if !ctx.same_on_all()
        && let Some(output) = ctx.backgrounds().into_iter().next()
        && let Ok(per_output) = ctx.entry(&format!("output.{output}"))
    {
        entry = per_output;
    }
    match entry.source {
        cosmic_bg_config::Source::Path(path) => Some(path),
        cosmic_bg_config::Source::Color(_) => None,
    }
}

pub fn current_wallpaper() -> Option<PathBuf> {
    let path = background_path()?;
    if path.is_dir() {
        image_files(&path).into_iter().next()
    } else if path.is_file() {
        Some(path)
    } else {
        None
    }
}

pub fn wallpaper_list() -> Vec<PathBuf> {
    let Some(path) = background_path() else {
        return Vec::new();
    };
    let dir = if path.is_dir() {
        path
    } else {
        match path.parent() {
            Some(parent) => parent.to_path_buf(),
            None => return Vec::new(),
        }
    };
    image_files(&dir)
}

pub fn set_wallpaper(path: &Path) -> Result<(), String> {
    let ctx = cosmic_bg_config::context().map_err(|err| err.to_string())?;
    let mut entry = ctx.default_background();
    entry.source = cosmic_bg_config::Source::Path(path.to_path_buf());
    ctx.0
        .set(cosmic_bg_config::DEFAULT_BACKGROUND, entry.clone())
        .map_err(|err| err.to_string())?;
    if !ctx.same_on_all() {
        for output in ctx.backgrounds() {
            let key = format!("output.{output}");
            if let Ok(mut per_output) = ctx.entry(&key) {
                per_output.source = entry.source.clone();
                let _ = ctx.0.set(&key, per_output);
            }
        }
    }
    Ok(())
}

fn image_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "jpg" | "jpeg" | "png" | "webp"
                    )
                })
                .unwrap_or(false)
        })
        .collect();
    paths.sort();
    paths
}

pub fn generate(
    path: &Path,
    apply: bool,
    contrast: f32,
    vibrancy: f32,
) -> Result<Palette, String> {
    let image = image::open(path).map_err(|err| err.to_string())?;
    let mut palette = palette_from_rgb(&image.thumbnail(64, 64).into_rgb8())
        .ok_or_else(|| "wallpaper has no pixels".to_string())?;
    if apply {
        apply_palette(&palette, contrast, vibrancy)?;
    }
    let colors = theme_colors(
        &palette,
        cosmic_bg_config::Mode::current() == cosmic_bg_config::Mode::Dark,
        contrast,
        vibrancy,
    );
    let srgb = |red: f32, green: f32, blue: f32| Srgb::new(red, green, blue);
    palette.colors = vec![
        srgb(colors.bg.red, colors.bg.green, colors.bg.blue),
        srgb(colors.primary_container.red, colors.primary_container.green, colors.primary_container.blue),
        srgb(colors.secondary_container.red, colors.secondary_container.green, colors.secondary_container.blue),
        colors.accent,
        colors.neutral_tint,
    ];
    Ok(palette)
}

fn palette_from_rgb(image: &RgbImage) -> Option<Palette> {
    let pixels: Vec<[f32; 3]> = image
        .pixels()
        .map(|p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0])
        .collect();
    if pixels.is_empty() {
        return None;
    }

    // Seed centroids with the most common 4-bit color buckets (deterministic, no RNG).
    let mut buckets = [0u32; 4096];
    for [r, g, b] in &pixels {
        buckets[((r * 15.0) as usize) << 8 | ((g * 15.0) as usize) << 4 | (b * 15.0) as usize] += 1;
    }
    let mut seeds: Vec<(u32, usize)> = buckets.iter().copied().enumerate().map(|(i, c)| (c, i)).collect();
    seeds.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let mut centroids: Vec<[f32; 3]> = seeds
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .take(CLUSTERS)
        .map(|(_, i)| {
            [
                ((i >> 8) & 15) as f32 / 15.0,
                ((i >> 4) & 15) as f32 / 15.0,
                (i & 15) as f32 / 15.0,
            ]
        })
        .collect();

    for _ in 0..8 {
        let mut sums = vec![[0.0f32; 3]; centroids.len()];
        let mut counts = vec![0u32; centroids.len()];
        for p in &pixels {
            let nearest = centroids
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| dist(a, p).total_cmp(&dist(b, p)))
                .map(|(i, _)| i)
                .unwrap_or(0);
            for c in 0..3 {
                sums[nearest][c] += p[c];
            }
            counts[nearest] += 1;
        }
        for (i, centroid) in centroids.iter_mut().enumerate() {
            if counts[i] > 0 {
                for c in 0..3 {
                    centroid[c] = sums[i][c] / counts[i] as f32;
                }
            }
        }
    }

    // Final member counts for the converged centroids.
    let mut counts = vec![0u32; centroids.len()];
    for p in &pixels {
        let nearest = centroids
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| dist(a, p).total_cmp(&dist(b, p)))
            .map(|(i, _)| i)
            .unwrap_or(0);
        counts[nearest] += 1;
    }

    let mut clusters: Vec<([f32; 3], u32)> = centroids
        .into_iter()
        .zip(counts)
        .filter(|(_, count)| *count > 0)
        .collect();
    clusters.sort_unstable_by(|a, b| b.1.cmp(&a.1));

    let total = pixels.len() as f32;
    let colors: Vec<Srgb<f32>> = clusters
        .iter()
        .map(|([r, g, b], _)| Srgb::new(*r, *g, *b))
        .collect();

    // Prefer chromatic clusters that cover a meaningful part of the image.
    let accent = clusters
        .iter()
        .map(|([r, g, b], count)| {
            let lch: Oklcha = Srgb::new(*r, *g, *b).into_color();
            let score = lch.chroma * lch.chroma * (0.35 + *count as f32 / total);
            (score, Srgb::new(*r, *g, *b))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, color)| color)
        .unwrap_or(colors[0]);

    Some(Palette { colors, accent })
}

fn dist(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

struct ThemeColors {
    accent: Srgb<f32>,
    bg: Srgba<f32>,
    primary_container: Srgba<f32>,
    secondary_container: Srgba<f32>,
    neutral_tint: Srgb<f32>,
}

fn oklcha(source: Oklcha, l: f32, chroma: f32) -> Oklcha {
    let mut c = source;
    c.l = l.clamp(0.0, 1.0);
    c.chroma = chroma.max(0.0);
    c
}

fn to_srgb(c: Oklcha) -> Srgb<f32> {
    let mut out = Srgb::from_color(c);
    out.clamp_assign();
    out
}

fn to_srgba(c: Oklcha) -> Srgba<f32> {
    let mut out = Srgba::from_color(c);
    out.clamp_assign();
    out.alpha = 1.0;
    out
}

fn theme_colors(palette: &Palette, dark: bool, contrast: f32, vibrancy: f32) -> ThemeColors {
    let contrast = contrast.clamp(0.0, 1.0);
    let sat = 0.5 + vibrancy.clamp(0.0, 1.0);
    let source: Oklcha = palette.accent.into_color();
    let base = source.chroma;
    // Grayscale wallpapers stay neutral instead of inventing a hue.
    let tinted = base >= 0.005;
    let scale = |factor: f32, min: f32, max: f32| {
        if tinted {
            (base * factor * sat).clamp(min * sat, max * sat)
        } else {
            0.0
        }
    };

    let accent = oklcha(
        source,
        if dark { 0.76 } else { 0.48 },
        scale(if dark { 2.2 } else { 2.0 }, if dark { 0.07 } else { 0.08 }, 0.14).min(0.16),
    );
    let (bg_l, primary_l, secondary_l) = if dark {
        (
            0.16 - 0.04 * contrast,
            0.17 + 0.08 * contrast,
            0.21 + 0.12 * contrast,
        )
    } else {
        (
            0.94 + 0.04 * contrast,
            0.94 - 0.04 * contrast,
            0.91 - 0.10 * contrast,
        )
    };
    let bg = oklcha(
        source,
        bg_l,
        scale(if dark { 0.15 } else { 0.06 }, if dark { 0.002 } else { 0.001 }, if dark { 0.006 } else { 0.004 }),
    );
    let primary_container = oklcha(
        source,
        primary_l,
        scale(if dark { 0.22 } else { 0.10 }, if dark { 0.003 } else { 0.002 }, if dark { 0.009 } else { 0.006 }),
    );
    let secondary_container = oklcha(
        source,
        secondary_l,
        scale(if dark { 0.28 } else { 0.12 }, if dark { 0.004 } else { 0.003 }, if dark { 0.011 } else { 0.008 }),
    );
    let neutral_tint = oklcha(
        source,
        0.5,
        scale(if dark { 0.25 } else { 0.12 }, if dark { 0.004 } else { 0.002 }, if dark { 0.010 } else { 0.007 }),
    );

    ThemeColors {
        accent: to_srgb(accent),
        bg: to_srgba(bg),
        primary_container: to_srgba(primary_container),
        secondary_container: to_srgba(secondary_container),
        neutral_tint: to_srgb(neutral_tint),
    }
}

fn apply_palette(palette: &Palette, contrast: f32, vibrancy: f32) -> Result<(), String> {
    let active_dark = cosmic_bg_config::Mode::current() == cosmic_bg_config::Mode::Dark;
    let mut active_theme = None;
    for dark in [true, false] {
        let (builder_id, theme_id, default_builder): (&str, &str, fn() -> ThemeBuilder) = if dark {
            (DARK_THEME_BUILDER_ID, DARK_THEME_ID, ThemeBuilder::dark)
        } else {
            (LIGHT_THEME_BUILDER_ID, LIGHT_THEME_ID, ThemeBuilder::light)
        };

        let builder_cfg =
            Config::new(builder_id, ThemeBuilder::VERSION).map_err(|err| err.to_string())?;
        // get_entry fills missing keys with ThemeBuilder::default() (dark), so only trust it
        // when a builder was actually stored for this mode.
        let mut builder = if builder_cfg.get_local::<CosmicPalette>("palette").is_ok() {
            ThemeBuilder::get_entry(&builder_cfg).unwrap_or_else(|(_, builder)| builder)
        } else {
            default_builder()
        };

        let colors = theme_colors(palette, dark, contrast, vibrancy);
        builder = builder
            .accent(colors.accent)
            .bg_color(colors.bg)
            .primary_container_bg(colors.primary_container)
            .neutral_tint(colors.neutral_tint);
        builder.secondary_container_bg = Some(colors.secondary_container);
        builder
            .write_entry(&builder_cfg)
            .map_err(|err| err.to_string())?;

        let theme = builder.build();
        let theme_cfg = Config::new(theme_id, Theme::VERSION).map_err(|err| err.to_string())?;
        theme
            .write_entry(&theme_cfg)
            .map_err(|err| err.to_string())?;
        // GTK3/4 CSS and qt5ct/qt6ct color schemes for both modes.
        theme.write_exports().map_err(|err| err.to_string())?;
        if dark == active_dark {
            active_theme = Some(theme);
        }
    }
    if let Some(theme) = active_theme {
        theme.apply_exports().map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::cosmic_theme::palette::color_difference::Wcag21RelativeContrast;

    #[test]
    fn picks_vivid_accent_from_mostly_gray_image() {
        let mut image = RgbImage::new(10, 10);
        for y in 0..10 {
            for x in 0..10 {
                let color = if x < 8 { [128, 128, 128] } else { [220, 30, 30] };
                image.put_pixel(x, y, image::Rgb(color));
            }
        }
        let palette = palette_from_rgb(&image).unwrap();
        assert!(palette.colors.len() >= 2);
        assert!(palette.accent.red > palette.accent.green);
        assert!(palette.accent.red > palette.accent.blue);
    }

    #[test]
    fn theme_colors_tint_surfaces_and_keep_accent_readable() {
        let palette = Palette {
            colors: vec![Srgb::new(0.62, 0.42, 0.33)],
            accent: Srgb::new(0.62, 0.42, 0.33),
        };
        for dark in [true, false] {
            let colors = theme_colors(&palette, dark, 0.5, 0.5);
            let bg = Srgb::new(colors.bg.red, colors.bg.green, colors.bg.blue);
            assert!(colors.accent.relative_contrast(bg) >= 4.5);
            let bg_l = Oklcha::from_color(colors.bg).l;
            let container = Oklcha::from_color(colors.primary_container);
            assert!(container.chroma > 0.005);
            assert!(if dark { container.l > bg_l + 0.03 } else { container.l + 0.03 < bg_l });
        }
        let low = theme_colors(&palette, true, 0.0, 0.5);
        let high = theme_colors(&palette, true, 1.0, 0.5);
        let spread = |c: &ThemeColors| {
            Oklcha::from_color(c.secondary_container).l - Oklcha::from_color(c.bg).l
        };
        assert!(spread(&high) > spread(&low));
        let dull = theme_colors(&palette, true, 0.5, 0.0);
        let vivid = theme_colors(&palette, true, 0.5, 1.0);
        assert!(Oklcha::from_color(vivid.accent).chroma > Oklcha::from_color(dull.accent).chroma);
        assert!(
            Oklcha::from_color(vivid.primary_container).chroma
                > Oklcha::from_color(dull.primary_container).chroma
        );
        let gray = Palette {
            colors: vec![Srgb::new(0.5, 0.5, 0.5)],
            accent: Srgb::new(0.5, 0.5, 0.5),
        };
        assert!(Oklcha::from_color(theme_colors(&gray, true, 0.5, 0.5).secondary_container).chroma < 1e-5);
    }

    #[test]
    fn empty_image_has_no_palette() {
        assert!(palette_from_rgb(&RgbImage::new(0, 0)).is_none());
    }

    #[test]
    fn apply_writes_dark_and_light_theme_configs() {
        let dir = std::env::temp_dir().join(format!(
            "cosmic-theme-gen-test-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: single-threaded test touching process env; unique temp config dir.
        unsafe { std::env::set_var("XDG_CONFIG_HOME", &dir) };
        let palette = Palette {
            colors: vec![Srgb::new(0.2, 0.3, 0.8)],
            accent: Srgb::new(0.9, 0.2, 0.2),
        };
        apply_palette(&palette, 0.5, 0.5).unwrap();
        for id in [DARK_THEME_ID, LIGHT_THEME_ID, DARK_THEME_BUILDER_ID, LIGHT_THEME_BUILDER_ID] {
            let path = dir.join("cosmic").join(id).join("v2").join("accent");
            assert!(path.exists(), "missing {}", path.display());
        }
        for path in [
            "gtk-4.0/cosmic/dark.css",
            "gtk-4.0/cosmic/light.css",
            "gtk-3.0/gtk.css",
            "gtk-4.0/gtk.css",
            "qt5ct/colors/CosmicDark.conf",
            "qt5ct/colors/CosmicLight.conf",
            "qt6ct/colors/CosmicDark.conf",
            "qt6ct/colors/CosmicLight.conf",
            "qt6ct/qt6ct.conf",
        ] {
            let path = dir.join(path);
            assert!(path.exists(), "missing {}", path.display());
        }

        let ctx = cosmic_bg_config::Mode::Dark.context().unwrap();
        ctx.0
            .set(
                cosmic_bg_config::DEFAULT_BACKGROUND,
                cosmic_bg_config::Entry::new(
                    "all".into(),
                    cosmic_bg_config::Source::Path("/a.jpg".into()),
                ),
            )
            .unwrap();
        set_wallpaper(Path::new("/b.jpg")).unwrap();
        let entry = cosmic_bg_config::Mode::Dark
            .context()
            .unwrap()
            .default_background();
        assert_eq!(
            entry.source,
            cosmic_bg_config::Source::Path("/b.jpg".into())
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
