use crate::{ast::ImageAsset, source::SourceMap};
use std::{io::BufReader, path::Path};

pub(crate) fn load(
    image: &mut ImageAsset,
    directory: &Path,
    sources: &mut SourceMap,
) -> Result<(), String> {
    let Some(path) = &image.path else {
        return Ok(());
    };
    if Path::new(path).is_absolute() {
        return Err("image paths must be relative to the declaring file".into());
    }
    let path = directory.join(path);
    sources.record_dependency(path.clone());
    let path = path
        .canonicalize()
        .map_err(|e| format!("could not read image `{}`: {e}", path.display()))?;
    sources.record_dependency(path.clone());
    let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
    let mut reader = png::Decoder::new(BufReader::new(file))
        .read_info()
        .map_err(|e| e.to_string())?;
    let info = reader.info();
    if !(1..=8192).contains(&info.width)
        || !(1..=8192).contains(&info.height)
        || info.bit_depth != png::BitDepth::Eight
        || !matches!(info.color_type, png::ColorType::Rgb | png::ColorType::Rgba)
    {
        return Err("expected an 8-bit RGB or RGBA PNG up to 8192 pixels per side".into());
    }
    image.width = info.width;
    image.height = info.height;
    let mut bytes = vec![0; reader.output_buffer_size().ok_or("PNG too large")?];
    let frame = reader.next_frame(&mut bytes).map_err(|e| e.to_string())?;
    if frame.width != image.width || frame.height != image.height {
        return Err("expected a full-size PNG frame".into());
    }
    if frame.color_type == png::ColorType::Rgb {
        image.rgba = bytes
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect();
    } else {
        for pixel in bytes.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            for c in &mut pixel[..3] {
                *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
            }
        }
        image.rgba = bytes;
    }
    Ok(())
}
