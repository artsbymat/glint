use super::{Preview, write_slug_file};
use image::codecs::{jpeg::JpegDecoder, png::PngDecoder, webp::WebPEncoder};
use image::{
    ColorType, DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, Limits,
    metadata::Orientation,
};
use paths_rs::port::slugify_file_path;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};

fn decode(mut decoder: impl ImageDecoder) -> io::Result<(DynamicImage, Orientation)> {
    let (width, height) = decoder.dimensions();
    Limits::default()
        .reserve(u64::from(width) * u64::from(height) * 4)
        .map_err(io::Error::other)?;
    let orientation = decoder.orientation().map_err(io::Error::other)?;
    let image = DynamicImage::from_decoder(decoder).map_err(io::Error::other)?;
    Ok((image, orientation))
}

fn encode(path: &Path, png: bool) -> io::Result<Option<Vec<u8>>> {
    let original = fs::File::open(path)?;
    let length = original.metadata()?.len();
    let reader = BufReader::new(original);

    let mut limits = Limits::default();
    limits.max_image_width = Some(16_383);
    limits.max_image_height = Some(16_383);

    let bytes = if png {
        let mut decoder = PngDecoder::with_limits(reader, limits).map_err(io::Error::other)?;
        if decoder.is_apng().map_err(io::Error::other)?
            || matches!(
                decoder.color_type(),
                ColorType::L16 | ColorType::La16 | ColorType::Rgb16 | ColorType::Rgba16
            )
        {
            return Ok(None);
        }
        let profile = decoder.icc_profile().map_err(io::Error::other)?;
        let (mut image, orientation) = decode(decoder)?;
        image.apply_orientation(orientation);
        let rgba = image.into_rgba8();
        let mut bytes = Vec::new();
        let mut encoder = WebPEncoder::new_lossless(&mut bytes);
        if let Some(profile) = profile {
            encoder.set_icc_profile(profile).map_err(io::Error::other)?;
        }
        encoder
            .encode(&rgba, rgba.width(), rgba.height(), ExtendedColorType::Rgba8)
            .map_err(io::Error::other)?;
        bytes
    } else {
        let mut decoder = JpegDecoder::new(reader).map_err(io::Error::other)?;
        decoder.set_limits(limits).map_err(io::Error::other)?;
        let (mut image, orientation) = decode(decoder)?;
        image.apply_orientation(orientation);
        let rgb = image.into_rgb8();
        webp::Encoder::from_rgb(&rgb, rgb.width(), rgb.height())
            .encode_simple(false, 82.0)
            .map_err(|err| io::Error::other(format!("WebP encoder: {err:?}")))?
            .to_vec()
    };
    Ok(((bytes.len() as u64) < length).then_some(bytes))
}

fn reservation_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

fn reserve_variant(original: &str, occupied: &mut HashSet<String>) -> String {
    let first = format!("{original}.webp");
    if occupied.insert(first.to_lowercase()) {
        return first;
    }
    let mut suffix = 2usize;
    loop {
        let name = format!("{original}-{suffix}.webp");
        if occupied.insert(name.to_lowercase()) {
            return name;
        }
        suffix += 1;
    }
}

pub(super) fn emit(
    content_dir: &Path,
    files: &[String],
    output: &Path,
    mut preview: Option<&mut Preview>,
) -> io::Result<HashMap<String, String>> {
    let mut emitted = HashSet::<PathBuf>::new();
    super::super::serve::collect(output, Path::new(""), &mut emitted)?;
    if let Some(state) = &preview {
        emitted.extend(state.keep.iter().cloned());
    }
    let mut occupied: HashSet<String> = emitted
        .iter()
        .flat_map(|path| path.ancestors().map(reservation_key))
        .collect();
    let mut variants = HashMap::new();
    let mut cache = HashMap::new();
    let mut seen = HashSet::new();
    for rel in files.iter().rev() {
        let png = match rel
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .as_deref()
        {
            Some("png") => true,
            Some("jpg" | "jpeg") => false,
            _ => continue,
        };
        let original = slugify_file_path(rel.clone(), false).map_err(io::Error::other)?;
        if !seen.insert(original.clone()) {
            continue;
        }
        let previous = preview.as_deref().and_then(|state| {
            (!state.changes.content.contains(rel))
                .then(|| state.image_cache.get(rel))
                .flatten()
                .map(|path| (state.root.clone(), path.clone()))
        });
        match previous {
            Some((_, None)) => {
                cache.insert(rel.clone(), None);
                continue;
            }
            Some((root, Some(previous))) if root.join(&previous).is_file() => {
                let name = reserve_variant(&original, &mut occupied);
                if previous == name {
                    if let Some(state) = preview.as_deref_mut() {
                        state.keep.insert(name.clone().into());
                    }
                } else {
                    let destination = output.join(&name);
                    if let Some(parent) = destination.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::copy(root.join(previous), destination)?;
                }
                cache.insert(rel.clone(), Some(name.clone()));
                variants.insert(original, name);
                continue;
            }
            _ => {}
        }

        let bytes = match encode(&content_dir.join(rel), png) {
            Ok(bytes) => bytes,
            Err(err) => {
                eprintln!("Warning: could not convert image '{rel}' to WebP: {err}");
                None
            }
        };
        let name = if let Some(bytes) = bytes {
            let name = reserve_variant(&original, &mut occupied);
            write_slug_file(output, &name, &bytes)?;
            variants.insert(original, name.clone());
            Some(name)
        } else {
            None
        };
        cache.insert(rel.clone(), name);
    }
    if let Some(state) = preview {
        state.image_cache = cache;
    }
    Ok(variants)
}
