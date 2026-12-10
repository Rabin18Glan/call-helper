use std::collections::HashMap;
use std::path::Path;

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// In-memory cache of decoded Slint contact images to avoid redundant disk I/O during UI updates.
#[derive(Default)]
pub struct ImageCache {
    entries: HashMap<String, Option<Image>>,
}

impl ImageCache {
    pub fn load(&mut self, path: &str) -> Option<Image> {
        if let Some(cached) = self.entries.get(path) {
            return cached.clone();
        }

        let loaded = decode_slint_image(Path::new(path));
        self.entries.insert(path.to_string(), loaded.clone());
        loaded
    }

    pub fn invalidate(&mut self, path: &str) {
        self.entries.remove(path);
    }

    pub fn retain_paths(&mut self, keep: &[String]) {
        self.entries.retain(|k, _| keep.iter().any(|p| p == k));
    }
}

fn decode_slint_image(path: &Path) -> Option<Image> {
    if !path.exists() {
        return None;
    }

    let rgba = match image::open(path) {
        Ok(img) => img.into_rgba8(),
        Err(err) => {
            log::warn!("Failed to decode contact photo {}: {err}", path.display());
            return None;
        }
    };

    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return None;
    }

    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba.as_raw(), width, height);
    Some(Image::from_rgba8(buffer))
}
