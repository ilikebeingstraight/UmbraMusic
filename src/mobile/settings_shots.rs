//! Run the ignored test once per UMBRA_SHOT_SIZE with corresponding UMBRA_INSETS.
//! Real phone frames, a silent backend and the same tessellated meshes as the GPU.
use std::collections::HashMap;

use egui::{ColorImage, Context, Pos2, Rect, TextureId, pos2, vec2};

use super::super::{App, LibTab, Page, testing::Tested};
use super::settings::Sub;

#[test]
#[ignore = "writes offline previews to shots/"]
fn settings_screens() {
    let (w, h) = match std::env::var("UMBRA_SHOT_SIZE").as_deref() {
        Ok("360x640") => (360, 640),
        Ok("480x1067") => (480, 1067),
        _ => panic!("Set UMBRA_SHOT_SIZE to 360x640 or 480x1067"),
    };
    let dir = std::path::PathBuf::from(format!("shots/{w}x{h}"));
    std::fs::create_dir_all(&dir).unwrap();
    let filter = std::env::var("UMBRA_SHOT_FILTER").unwrap_or_default();
    let mut capture = |name: &str, app: &mut Tested| {
        if !filter.is_empty() && !filter.split(',').any(|prefix| name.starts_with(prefix)) {
            return;
        }
        let ctx = Context::default();
        crate::theme::install_style(&ctx);
        // The font cache is shared across contexts in a single process.
        crate::theme::install_fonts(&ctx, "inter", &[]);
        crate::theme::install_fonts(&ctx, "plusjakartasans", &[]);
        app.ctx = ctx.clone();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32));
        let mut textures = HashMap::<TextureId, ColorImage>::new();
        let mut shapes = Vec::new();
        for t in [0.0, 0.1, 0.25, 0.45, 0.75, 1.1] {
            let mut raw = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(t),
                focused: true,
                ..Default::default()
            };
            super::input(&mut raw);
            let mut out = ctx.run_ui(raw, |ui| match name {
                "browser-retry" | "browser-waiting" => super::super::account::stage_browser(ui, name == "browser-waiting"),
                _ => super::show(app, ui, t),
            });
            for (id, changes) in &out.textures_delta.set {
                for change in changes {
                    let egui::ImageData::Color(img) = &change.image;
                    if let Some([x, y]) = change.pos {
                        let dest = textures.get_mut(id).unwrap();
                        let [width, height] = img.size;
                        for row in 0..height {
                            let start = x + (y + row) * dest.size[0];
                            dest.pixels[start..start + width].copy_from_slice(&img.pixels[row * width..(row + 1) * width]);
                        }
                    } else {
                        textures.insert(*id, (**img).clone());
                    }
                }
            }
            out.textures_delta.clear();
            shapes = out.shapes;
        }
        let mut image = image::RgbImage::new(w, h);
        for draw in ctx.tessellate(shapes, 1.0) {
            let egui::epaint::Primitive::Mesh(mesh) = draw.primitive else {
                continue;
            };
            let tex = &textures[&mesh.texture_id];
            let [tw, th] = tex.size;
            for tri in mesh.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize]);
                let bounds = Rect::from_points(&[a.pos, b.pos, c.pos])
                    .intersect(draw.clip_rect)
                    .intersect(screen);
                let det = |v: egui::Vec2, u: egui::Vec2| v.x * u.y - v.y * u.x;
                let den = det(b.pos - a.pos, c.pos - a.pos);
                if den.abs() < 1e-6 {
                    continue;
                }
                for y in bounds.top().round() as u32..bounds.bottom().round() as u32 {
                    for x in bounds.left().round() as u32..bounds.right().round() as u32 {
                        let at = pos2(x as f32 + 0.501, y as f32 + 0.503) - a.pos;
                        let v = det(at, c.pos - a.pos) / den;
                        let u = det(b.pos - a.pos, at) / den;
                        if v < 0. || u < 0. || v + u > 1.0 {
                            continue;
                        }
                        let uv = a.uv + (b.uv - a.uv) * v + (c.uv - a.uv) * u;
                        let rgba = tex.pixels[((uv.x * tw as f32) as usize).min(tw - 1) + tw * ((uv.y * th as f32) as usize).min(th - 1)];
                        let color = |k: usize| {
                            (a.color[k] as f32 * (1. - v - u) + b.color[k] as f32 * v + c.color[k] as f32 * u) * rgba[k] as f32 / 255.
                        };
                        let dest = image.get_pixel_mut(x, y);
                        let remain = 1. - color(3) / 255.;
                        for k in 0..3 {
                            dest[k] = (color(k) + dest[k] as f32 * remain).round() as u8;
                        }
                    }
                }
            }
        }
        image.save(dir.join(format!("{name}.png"))).unwrap();
        println!("Saved {name}");
    };
    for (sub, name) in [
        (Sub::None, "settings"),
        (Sub::None, "settings-search"),
        (Sub::Playback, "playback"),
        (Sub::Content, "content"),
        (Sub::Language, "language"),
        (Sub::Interface, "app-language"),
        (Sub::MusicLanguage, "music-language"),
        (Sub::Country, "country"),
        (Sub::Downloads, "downloads"),
        (Sub::ConfirmCleanup, "auto-delete"),
        (Sub::DownloadOptions, "files"),
        (Sub::DownloadFolder, "folder"),
        (Sub::MoveFiles, "move"),
        (Sub::Storage, "storage"),
        (Sub::ClearCache, "clear-cache"),
        (Sub::Privacy, "privacy"),
        (Sub::ClearHistory, "clear-history"),
        (Sub::MostPlayed, "most-played"),
        (Sub::ExportHistory, "export-history"),
        (Sub::Accounts, "accounts"),
        (Sub::Accounts, "accounts-sign-out"),
        (Sub::Synced, "sync"),
        (Sub::Network, "network"),
        (Sub::Network, "network-custom"),
        (Sub::Output, "output"),
        (Sub::Backup, "backup"),
        (Sub::BackupExport, "backup-export"),
        (Sub::BackupImport, "backup-import"),
        (Sub::About, "about"),
        (Sub::Licences, "licenses"),
        (Sub::Notice(1), "notice"),
    ] {
        let mut app = App::for_tests();
        (app.settings_open, app.mobile.sub) = (true, sub);
        match sub {
            Sub::None if name == "settings-search" => app.settings_query = "backup".into(),
            Sub::Network if name == "network-custom" => app.proxy_mode = crate::proxy::Setting::Custom(String::new()),
            Sub::Accounts if name == "accounts-sign-out" => (app.logged_in, app.mobile.sign_out) = (true, Some(super::settings::SignOut::YouTube)),
            Sub::Storage => app.audio_cache = true,
            Sub::DownloadFolder => super::document_tree::stage_picker(&mut app),
            Sub::MoveFiles => super::document_tree::stage_move(&mut app),
            Sub::BackupImport => super::backup::stage_import(&mut app),
            _ => {}
        }
        capture(name, &mut app);
    }
    let mut app = App::for_tests();
    app.go(Page::Library(LibTab::Playlists));
    capture("library", &mut app);
    capture("browser-retry", &mut app);
    capture("browser-waiting", &mut app);
    super::sources::scenes(&mut capture);
    super::speakers::scenes(&mut capture);
    super::offline::scenes(&mut capture);
    super::sync_lists::scenes(&mut capture);
    super::transfer_shots::scenes(&mut capture);
}
