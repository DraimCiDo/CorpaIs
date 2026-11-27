//! PNG и data URL для картинок буфера и значков.

use base64::Engine;

pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(out)
}

/// Читает только то, что пишет `encode_png`: RGBA по 8 бит.
pub fn decode_png(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let decoder = png::Decoder::new(std::io::Cursor::new(data));
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    buffer.truncate(info.buffer_size());
    Some((info.width, info.height, buffer))
}

/// Уменьшает RGBA так, чтобы большая сторона не превышала `max`.
pub fn shrink(width: u32, height: u32, rgba: &[u8], max: u32) -> (u32, u32, Vec<u8>) {
    let largest = width.max(height);
    if largest <= max {
        return (width, height, rgba.to_vec());
    }
    let new_width = (width * max / largest).max(1);
    let new_height = (height * max / largest).max(1);
    let mut out = Vec::with_capacity((new_width * new_height * 4) as usize);
    for y in 0..new_height {
        let source_y = (y * height / new_height) as usize;
        for x in 0..new_width {
            let source_x = (x * width / new_width) as usize;
            let i = (source_y * width as usize + source_x) * 4;
            out.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    (new_width, new_height, out)
}

pub fn data_url(mime: &str, data: &[u8]) -> String {
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(data)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_round_trip() {
        let pixels = vec![10, 20, 30, 255, 40, 50, 60, 128];
        let png = encode_png(2, 1, &pixels).unwrap();
        assert_eq!(decode_png(&png).unwrap(), (2, 1, pixels));
    }

    #[test]
    fn shrink_keeps_proportions() {
        let (w, h, data) = shrink(400, 200, &vec![0; 400 * 200 * 4], 100);
        assert_eq!((w, h, data.len()), (100, 50, 100 * 50 * 4));
    }
}
