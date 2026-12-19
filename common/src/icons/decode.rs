use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, OnceLock},
};

use blit_gui::image::{ImageData, ImageFormat, ImagePixels};

use super::Icon;

static SVG_OPTIONS: LazyLock<resvg::usvg::Options> = LazyLock::new(resvg::usvg::Options::default);

type TreeCell = Arc<OnceLock<Option<Arc<resvg::usvg::Tree>>>>;

// parsing is the expensive part of an SVG, so keep the tree and only render it again
static SVG_TREES: LazyLock<Mutex<HashMap<String, TreeCell>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn decode(icon: &Icon, size: u32) -> Option<ImageData> {
    match icon {
        Icon::Png(path) => decode_png(path, size),
        Icon::Svg(path) => decode_svg(path, size),
    }
}

fn decode_png(path: &str, size: u32) -> Option<ImageData> {
    let bytes = std::fs::read(path).ok()?;
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let image = image::imageops::resize(&image, size, size, image::imageops::FilterType::Triangle);

    Some(ImageData::new(
        ImagePixels::Owned(image.into_raw().into_boxed_slice()),
        ImageFormat::Rgba8,
        size,
        size,
    ))
}

fn svg_tree(path: &str) -> Option<Arc<resvg::usvg::Tree>> {
    let cell = {
        let mut trees = SVG_TREES.lock().unwrap();

        match trees.get(path) {
            Some(cell) => cell.clone(),
            None => trees.entry(path.to_string()).or_default().clone(),
        }
    };

    cell.get_or_init(|| {
        let data = std::fs::read(path).ok()?;

        let resolvers = resvg::usvg::Resolvers::default();

        resvg::usvg::Tree::from_data(&data, &SVG_OPTIONS, &resolvers)
            .ok()
            .map(Arc::new)
    })
    .clone()
}

fn decode_svg(path: &str, size: u32) -> Option<ImageData> {
    let tree = svg_tree(path)?;

    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;

    let source = tree.size();
    let scale = (size as f32 / source.width()).min(size as f32 / source.height());
    let x = (size as f32 - source.width() * scale) / 2.0;
    let y = (size as f32 - source.height() * scale) / 2.0;

    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(x, y);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    Some(ImageData::new(
        ImagePixels::Owned(pixmap.take().into_boxed_slice()),
        ImageFormat::Rgba8Premultiplied,
        size,
        size,
    ))
}
