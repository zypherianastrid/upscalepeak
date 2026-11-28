use std::borrow::Cow;

use gpui::{App, AssetSource, Result, SharedString};

const EMBEDDED_ASSETS: &[(&str, &[u8])] = &[
    // Poppins fonts
    (
        "fonts/poppins/Poppins-Regular.ttf",
        include_bytes!("../../../assets/fonts/poppins/Poppins-Regular.ttf"),
    ),
    (
        "fonts/poppins/Poppins-Medium.ttf",
        include_bytes!("../../../assets/fonts/poppins/Poppins-Medium.ttf"),
    ),
    (
        "fonts/poppins/Poppins-SemiBold.ttf",
        include_bytes!("../../../assets/fonts/poppins/Poppins-SemiBold.ttf"),
    ),
    (
        "fonts/poppins/Poppins-Bold.ttf",
        include_bytes!("../../../assets/fonts/poppins/Poppins-Bold.ttf"),
    ),
    (
        "fonts/poppins/Poppins-ExtraBold.ttf",
        include_bytes!("../../../assets/fonts/poppins/Poppins-ExtraBold.ttf"),
    ),
    (
        "fonts/poppins/Poppins-Black.ttf",
        include_bytes!("../../../assets/fonts/poppins/Poppins-Black.ttf"),
    ),
    // Application icons
    (
        "icons/icon-128.png",
        include_bytes!("../../../assets/icons/icon-128.png"),
    ),
    (
        "icons/icon-512.png",
        include_bytes!("../../../assets/icons/icon-512.png"),
    ),
    (
        "icons/icon.png",
        include_bytes!("../../../assets/icons/icon.png"),
    ),
    (
        "icons/upscayl.ico",
        include_bytes!("../../../assets/icons/upscayl.ico"),
    ),
    // Built-in model before/after previews
    (
        "model-comparison/upscayl-standard-4x/before.webp",
        include_bytes!("../../../assets/model-comparison/upscayl-standard-4x/before.webp"),
    ),
    (
        "model-comparison/upscayl-standard-4x/after.webp",
        include_bytes!("../../../assets/model-comparison/upscayl-standard-4x/after.webp"),
    ),
    (
        "model-comparison/upscayl-lite-4x/before.webp",
        include_bytes!("../../../assets/model-comparison/upscayl-lite-4x/before.webp"),
    ),
    (
        "model-comparison/upscayl-lite-4x/after.webp",
        include_bytes!("../../../assets/model-comparison/upscayl-lite-4x/after.webp"),
    ),
    (
        "model-comparison/high-fidelity-4x/before.webp",
        include_bytes!("../../../assets/model-comparison/high-fidelity-4x/before.webp"),
    ),
    (
        "model-comparison/high-fidelity-4x/after.webp",
        include_bytes!("../../../assets/model-comparison/high-fidelity-4x/after.webp"),
    ),
    (
        "model-comparison/remacri-4x/before.webp",
        include_bytes!("../../../assets/model-comparison/remacri-4x/before.webp"),
    ),
    (
        "model-comparison/remacri-4x/after.webp",
        include_bytes!("../../../assets/model-comparison/remacri-4x/after.webp"),
    ),
    (
        "model-comparison/ultramix-balanced-4x/before.webp",
        include_bytes!("../../../assets/model-comparison/ultramix-balanced-4x/before.webp"),
    ),
    (
        "model-comparison/ultramix-balanced-4x/after.webp",
        include_bytes!("../../../assets/model-comparison/ultramix-balanced-4x/after.webp"),
    ),
    (
        "model-comparison/ultrasharp-4x/before.webp",
        include_bytes!("../../../assets/model-comparison/ultrasharp-4x/before.webp"),
    ),
    (
        "model-comparison/ultrasharp-4x/after.webp",
        include_bytes!("../../../assets/model-comparison/ultrasharp-4x/after.webp"),
    ),
    (
        "model-comparison/digital-art-4x/before.webp",
        include_bytes!("../../../assets/model-comparison/digital-art-4x/before.webp"),
    ),
    (
        "model-comparison/digital-art-4x/after.webp",
        include_bytes!("../../../assets/model-comparison/digital-art-4x/after.webp"),
    ),
];

fn normalize_asset_path(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches('/').to_string()
}

/// Embedded static asset provider implementing GPUI's [`AssetSource`].
#[derive(Debug, Clone, Copy, Default)]
pub struct EmbeddedAssets;

impl EmbeddedAssets {
    /// Returns all embedded Poppins font payloads for registration in GPUI's `TextSystem`.
    pub fn poppins_fonts() -> Vec<Cow<'static, [u8]>> {
        EMBEDDED_ASSETS
            .iter()
            .filter(|(key, _)| key.starts_with("fonts/poppins/"))
            .map(|(_, bytes)| Cow::Borrowed(*bytes))
            .collect()
    }

    /// Registers the embedded Poppins font family into GPUI's `TextSystem`.
    pub fn register_fonts(cx: &App) -> anyhow::Result<()> {
        cx.text_system().add_fonts(Self::poppins_fonts())
    }

    /// Returns embedded `(before_path, after_path)` keys for built-in models when present.
    #[allow(dead_code)]
    pub fn model_comparison_paths(model_id: &str) -> Option<(String, String)> {
        let before = format!("model-comparison/{model_id}/before.webp");
        let after = format!("model-comparison/{model_id}/after.webp");
        let has_both = EMBEDDED_ASSETS.iter().any(|(k, _)| *k == before)
            && EMBEDDED_ASSETS.iter().any(|(k, _)| *k == after);
        has_both.then_some((before, after))
    }
}

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let normalized = normalize_asset_path(path);
        Ok(EMBEDDED_ASSETS
            .iter()
            .find(|(key, _)| *key == normalized)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let normalized = normalize_asset_path(path);
        let prefix = normalized.trim_end_matches('/');
        let items = EMBEDDED_ASSETS
            .iter()
            .filter(|(key, _)| {
                if prefix.is_empty() {
                    true
                } else {
                    key.starts_with(prefix)
                        && (key.len() == prefix.len()
                            || key.as_bytes().get(prefix.len()) == Some(&b'/'))
                }
            })
            .map(|(key, _)| SharedString::from(*key))
            .collect();
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use upscayl_core::BUILT_IN_MODELS;

    #[test]
    fn test_embedded_assets_loads_fonts_icons_and_comparisons() {
        let assets = EmbeddedAssets;
        let fonts = EmbeddedAssets::poppins_fonts();
        assert_eq!(fonts.len(), 6);
        assert!(fonts.iter().all(|f| !f.is_empty()));

        assert!(assets.load("icons/icon-128.png").unwrap().is_some());
        assert!(assets.load("/icons/icon-512.png").unwrap().is_some());
        assert!(assets.load("icons/icon.png").unwrap().is_some());
        assert!(assets.load("icons\\upscayl.ico").unwrap().is_some());
        for model in BUILT_IN_MODELS {
            assert!(EmbeddedAssets::model_comparison_paths(model).is_some());
            assert!(
                assets
                    .load(&format!("model-comparison/{model}/before.webp"))
                    .unwrap()
                    .is_some()
            );
            assert!(
                assets
                    .load(&format!("model-comparison/{model}/after.webp"))
                    .unwrap()
                    .is_some()
            );
        }
        assert!(EmbeddedAssets::model_comparison_paths("custom-model").is_none());
        assert!(assets.load("nonexistent/file.png").unwrap().is_none());
        assert_eq!(assets.list("fonts/poppins").unwrap().len(), 6);
        assert_eq!(assets.list("").unwrap().len(), EMBEDDED_ASSETS.len());
    }
}
