//! A cover may scroll away between asking for it and uploading its texture.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use egui::load::{BytesPoll, ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint};
use egui_extras::loaders::image_loader::ImageCrateLoader;

#[derive(Default)]
struct Pending {
    // Estimated RGBA bytes and whether the cover was drawn this pass.
    covers: HashMap<String, (u64, bool)>,
    waiting: bool,
    freed: bool,
}

#[derive(Default)]
struct Covers {
    decoder: ImageCrateLoader,
    pending: Mutex<Pending>,
}

pub fn install(ctx: &egui::Context) {
    let covers = Arc::new(Covers::default());
    ctx.add_image_loader(covers.clone());
    ctx.on_end_pass("phone covers", Arc::new(move |ui| {
        let mut p = covers.pending.lock().unwrap();
        let before = p.covers.len();
        p.covers.retain(|uri, (_, drawn)| {
            if std::mem::take(drawn) {
                return true;
            }
            // Forget also cancels delivery by an unfinished decoder.
            covers.decoder.forget(uri);
            false
        });
        if p.waiting && (p.freed || before != p.covers.len()) {
            ui.ctx().request_repaint();
        }
        (p.waiting, p.freed) = (false, false);
    }));
}

impl ImageLoader for Covers {
    fn id(&self) -> &str {
        egui::generate_loader_id!(Covers)
    }

    fn load(&self, ctx: &egui::Context, uri: &str, hint: SizeHint) -> ImageLoadResult {
        if !uri.starts_with("https://") && !uri.starts_with("http://") && !uri.starts_with(crate::images::FILE_COVER) {
            return Err(LoadError::NotSupported);
        }
        let mut p = self.pending.lock().unwrap();
        if let Some((_, drawn)) = p.covers.get_mut(uri) {
            *drawn = true;
        } else {
            let bytes = match ctx.try_load_bytes(uri)? {
                BytesPoll::Pending { size } => return Ok(ImagePoll::Pending { size }),
                BytesPoll::Ready { bytes, .. } => bytes,
            };
            let (w, h) = image::ImageReader::new(std::io::Cursor::new(bytes.as_ref()))
                .with_guessed_format().ok().and_then(|r| r.into_dimensions().ok())
                .ok_or_else(|| LoadError::Loading("invalid cover".into()))?;
            let size = (w as u64 * h as u64).saturating_mul(4);
            if size > 64 * 1024 * 1024 {
                return Err(LoadError::Loading("cover too large".into()));
            }
            // Allow one high-resolution file cover on its own.
            let mut decoding = p.covers.values().map(|(n, _)| *n).filter(|n| *n != 0).peekable();
            if decoding.peek().is_some() && (decoding.clone().count() >= 8 || decoding.sum::<u64>() + size > 32 * 1024 * 1024) {
                p.waiting = true;
                return Ok(ImagePoll::Pending { size: None });
            }
            p.covers.insert(uri.to_owned(), (size, true));
        }
        drop(p);
        let result = self.decoder.load(ctx, uri, hint);
        // A bad image is cached too. Retire it when it scrolls out of sight.
        if result.is_err() {
            let mut p = self.pending.lock().unwrap();
            if let Some((size, _)) = p.covers.get_mut(uri) && std::mem::take(size) != 0 {
                p.freed = true;
            }
        }
        result
    }

    fn forget(&self, uri: &str) {
        let mut p = self.pending.lock().unwrap();
        if p.covers.remove(uri).is_some() {
            p.freed = true;
        }
        self.decoder.forget(uri);
    }

    fn forget_all(&self) {
        *self.pending.lock().unwrap() = Pending::default();
        self.decoder.forget_all();
    }

    fn byte_size(&self) -> usize {
        self.decoder.byte_size()
    }

    fn has_pending(&self) -> bool {
        self.decoder.has_pending()
    }
}

#[test]
fn a_cover_that_left_the_screen_does_not_stay_decoded() {
    let ctx = egui::Context::default();
    install(&ctx);
    let uri = "song-cover://test";
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(8, 8).write_to(&mut png, image::ImageFormat::Png).unwrap();
    ctx.include_bytes(uri, png.into_inner());
    ctx.run_ui(Default::default(), |_| {
        ctx.try_load_image(uri, SizeHint::default()).unwrap();
    }).textures_delta.clear();
    let loaders = ctx.loaders();
    let loader = loaders.image.lock().last().unwrap().clone();
    assert!(loader.has_pending() || loader.byte_size() > 0);
    ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
    assert!(!loader.has_pending());
    assert_eq!(loader.byte_size(), 0);
}
