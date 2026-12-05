//! BL1165: retain worker state across grid paints and display actual image pixels.
use crate::model::thumbnails::{ThumbCache, ThumbStatus};
use sankasi_toolkit::{
    icons::{blit_icon, IconBitmap},
    render::Renderer,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

struct Raster {
    stamp: (SystemTime, u64),
    size: u32,
    bitmap: IconBitmap,
}

pub struct GridThumbnails {
    cache: ThumbCache,
    rasters: RefCell<HashMap<PathBuf, Raster>>,
    pending: Cell<bool>,
    /// BL1911: which paint this is and how many thumbnails it has asked for, so the budget serves what is visible now.
    frame: Cell<u64>,
    seq: Cell<u64>,
    /// BL2632: the thumbnail size and remote-places choices of the Preferences sheet, re-read every half second of frames.
    prefs: Cell<crate::files_prefs::Prefs>,
}

impl GridThumbnails {
    pub fn new() -> Self {
        Self {
            cache: ThumbCache::new(),
            rasters: RefCell::new(HashMap::new()),
            pending: Cell::new(false),
            frame: Cell::new(0),
            seq: Cell::new(0),
            prefs: Cell::new({ let p = crate::files_prefs::load(); crate::view::set_tile_tier(p.thumb); p }),
        }
    }

    pub fn begin_frame(&self) {
        self.pending.set(false);
        self.frame.set(self.frame.get() + 1);
        self.seq.set(0);
        if self.frame.get() % 30 == 0 {
            let p = crate::files_prefs::load();
            crate::view::set_tile_tier(p.thumb);
            self.prefs.set(p);
        }
    }
    pub fn pending(&self) -> bool {
        self.pending.get()
    }

    /// Decoding/generation runs on the existing worker. Only the bounded cache
    /// PNG is rasterized here per source version/scale, never the source image.
    pub fn draw(&self, buf: &mut Renderer, path: &Path, x: i32, y: i32, size: u32) -> bool {
        // BL2632: Small draws the thumbnail at three quarters of the tile
        let tile = size;
        let size = (size as f32 * self.prefs.get().thumb.scale()).round() as u32;
        let (x, y) = (x + (tile - size) as i32 / 2, y + (tile - size) as i32 / 2);
        let thumb = match self.cache.get(path) {
            Some(ThumbStatus::Hit(thumb)) => thumb,
            Some(ThumbStatus::Miss) => {
                self.rasters.borrow_mut().remove(path);
                return false;
            }
            Some(ThumbStatus::Pending) => {
                self.pending.set(true);
                return false;
            }
            None => {
                self.rasters.borrow_mut().remove(path);
                self.cache.mark_pending(path);
                // BL1911: through the budget: visible first, a few at a time, remote places rate limited
                let remote = matches!(crate::capabilities::detect(path), crate::capabilities::ProviderKind::Smb | crate::capabilities::ProviderKind::Sftp);
                // BL2632: remote places get no thumbnails when the preference is off
                if remote && !self.prefs.get().remote_thumbs {
                    return false;
                }
                let (cache, p) = (self.cache.clone(), path.to_path_buf());
                self.seq.set(self.seq.get() + 1);
                crate::thumb_budget::service().request(path, remote, self.frame.get(), self.seq.get(), Box::new(move || cache.generate_and_record(&p)));
                self.pending.set(true);
                return false;
            }
        };
        let Ok(meta) = std::fs::metadata(path) else {
            return false;
        };
        let Ok(mtime) = meta.modified() else {
            return false;
        };
        let stamp = (mtime, meta.len());
        let scale = buf.scale_f().ceil() as u32;
        let mut rasters = self.rasters.borrow_mut();
        if !rasters
            .get(path)
            .is_some_and(|r| r.stamp == stamp && r.size == size && r.bitmap.scale == scale)
        {
            let Ok(image) = image::open(thumb) else {
                return false;
            };
            let pixels = crate::thumbnail_pixels::reduce(&image, size * scale);
            // Pad to logical pixel boundaries so fractional and integer scales
            // share the toolkit's alpha-correct image compositor.
            let width = pixels.width().div_ceil(scale);
            let height = pixels.height().div_ceil(scale);
            let mut padded = image::RgbaImage::new(width * scale, height * scale);
            image::imageops::overlay(&mut padded, &pixels, 0, 0);
            if rasters.len() >= 256 {
                rasters.clear();
            }
            rasters.insert(
                path.to_path_buf(),
                Raster {
                    stamp,
                    size,
                    bitmap: IconBitmap {
                        width,
                        height,
                        scale,
                        pixels: padded.into_raw(),
                    },
                },
            );
        }
        let bitmap = &rasters.get(path).unwrap().bitmap;
        blit_icon(
            buf,
            bitmap,
            x + (size - bitmap.width) as i32 / 2,
            y + (size - bitmap.height) as i32 / 2,
        );
        true
    }
}
