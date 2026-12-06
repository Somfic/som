//! Turns the scene's DDS pictures (DXT1, DXT5 and ATI2, with their mip chains) into PNGs the loader
//! reads, at a smaller size when asked: the mip that is small enough, not a resize.

use std::fs;
use std::path::Path;

/// What a picture holds, which is in its name: a normal map needs its blue made and its green turned.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Colour,
    Data,
    Normal,
}

pub struct Image {
    pub width: usize,
    pub height: usize,
    /// Red, green, blue, alpha, a byte each.
    pub pixels: Vec<u8>,
}

#[derive(Debug)]
pub struct Made {
    /// Some pixel has an alpha below 255.
    pub translucent: bool,
}

fn rgb565(c: u16) -> [u8; 3] {
    let (r, g, b) = ((c >> 11) & 31, (c >> 5) & 63, c & 31);
    [((r * 255 + 15) / 31) as u8, ((g * 255 + 31) / 63) as u8, ((b * 255 + 15) / 31) as u8]
}

/// A block of colour: sixteen pixels' red, green, blue and alpha.
fn colour_block(b: &[u8], four_colours: bool) -> [[u8; 4]; 16] {
    let (c0, c1) = (u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]));
    let (a, z) = (rgb565(c0), rgb565(c1));
    let mix = |p: u32, q: u32, from: [u8; 3], to: [u8; 3]| [0, 1, 2].map(|i| ((from[i] as u32 * p + to[i] as u32 * q) / (p + q)) as u8);
    let mut palette = [[0u8; 4]; 4];
    palette[0] = [a[0], a[1], a[2], 255];
    palette[1] = [z[0], z[1], z[2], 255];
    if c0 > c1 || four_colours {
        let (p, q) = (mix(2, 1, a, z), mix(1, 2, a, z));
        palette[2] = [p[0], p[1], p[2], 255];
        palette[3] = [q[0], q[1], q[2], 255];
    } else {
        let m = mix(1, 1, a, z);
        palette[2] = [m[0], m[1], m[2], 255];
        palette[3] = [0, 0, 0, 0];
    }
    let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    std::array::from_fn(|i| palette[((bits >> (2 * i)) & 3) as usize])
}

/// A block of one channel, as BC4 has it: two end values, and three bits a pixel between them.
fn channel_block(b: &[u8]) -> [u8; 16] {
    let (e0, e1) = (b[0] as u32, b[1] as u32);
    let mut palette = [0u8; 8];
    palette[0] = e0 as u8;
    palette[1] = e1 as u8;
    if e0 > e1 {
        for i in 1..7 {
            palette[i + 1] = (((7 - i as u32) * e0 + i as u32 * e1) / 7) as u8;
        }
    } else {
        for i in 1..5 {
            palette[i + 1] = (((5 - i as u32) * e0 + i as u32 * e1) / 5) as u8;
        }
        palette[6] = 0;
        palette[7] = 255;
    }
    let bits = u64::from_le_bytes([b[2], b[3], b[4], b[5], b[6], b[7], 0, 0]);
    std::array::from_fn(|i| palette[((bits >> (3 * i)) & 7) as usize])
}

fn decode(data: &[u8], fourcc: &[u8], width: usize, height: usize) -> Result<Image, String> {
    let size = match fourcc {
        b"DXT1" => 8,
        b"DXT5" | b"ATI2" => 16,
        other => return Err(format!("a DDS of format {:?}", String::from_utf8_lossy(other))),
    };
    let (bx, by) = (width.div_ceil(4), height.div_ceil(4));
    if data.len() < bx * by * size {
        return Err("a DDS that ends early".into());
    }
    let mut pixels = vec![255u8; width * height * 4];
    for y in 0..by {
        for x in 0..bx {
            let b = &data[(y * bx + x) * size..][..size];
            let texels: [[u8; 4]; 16] = match fourcc {
                b"DXT1" => colour_block(b, false),
                b"DXT5" => {
                    let mut t = colour_block(&b[8..], true);
                    let alpha = channel_block(b);
                    for i in 0..16 {
                        t[i][3] = alpha[i];
                    }
                    t
                }
                _ => {
                    let (r, g) = (channel_block(b), channel_block(&b[8..]));
                    std::array::from_fn(|i| [r[i], g[i], 0, 255])
                }
            };
            for (i, t) in texels.iter().enumerate() {
                let (px, py) = (x * 4 + i % 4, y * 4 + i / 4);
                if px < width && py < height {
                    pixels[(py * width + px) * 4..][..4].copy_from_slice(t);
                }
            }
        }
    }
    Ok(Image { width, height, pixels })
}

/// Half the size, each pixel the mean of four.
fn halve(image: &Image) -> Image {
    let (width, height) = ((image.width / 2).max(1), (image.height / 2).max(1));
    let mut pixels = vec![0u8; width * height * 4];
    for y in 0..height {
        for x in 0..width {
            for c in 0..4 {
                let at = |dx: usize, dy: usize| {
                    let (sx, sy) = ((x * 2 + dx).min(image.width - 1), (y * 2 + dy).min(image.height - 1));
                    image.pixels[(sy * image.width + sx) * 4 + c] as u32
                };
                pixels[(y * width + x) * 4 + c] = ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8;
            }
        }
    }
    Image { width, height, pixels }
}

/// The DDS at `path` as pixels no more than `max` across (0 for the picture's own size).
pub fn read(path: &Path, kind: Kind, max: usize) -> Result<Image, String> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if data.len() < 128 || &data[..4] != b"DDS " {
        return Err(format!("{} isn't a DDS", path.display()));
    }
    let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let (height, width, mips) = (word(12), word(16), word(28).max(1));
    let fourcc = &data[84..88];
    let size = if fourcc == b"DXT1" { 8 } else { 16 };
    // Walk down the chain to the first mip that is small enough.
    let (mut at, mut w, mut h) = (128, width, height);
    for _ in 1..mips {
        if max == 0 || w.max(h) <= max {
            break;
        }
        at += w.div_ceil(4) * h.div_ceil(4) * size;
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    let mut image = decode(&data[at.min(data.len())..], fourcc, w, h).map_err(|e| format!("{}: {e}", path.display()))?;
    while max != 0 && image.width.max(image.height) > max {
        image = halve(&image);
    }
    if kind == Kind::Normal {
        // The map is two channels: DirectX's green points down, glTF's up, and blue is what makes it a unit.
        for p in image.pixels.chunks_exact_mut(4) {
            let (x, y) = (p[0] as f32 / 127.5 - 1.0, 1.0 - p[1] as f32 / 127.5);
            let z = (1.0 - x * x - y * y).max(0.0).sqrt();
            p[1] = 255 - p[1];
            p[2] = ((z * 0.5 + 0.5) * 255.0).round() as u8;
        }
    }
    Ok(image)
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], body: &[u8]) {
    out.extend((body.len() as u32).to_be_bytes());
    let from = out.len();
    out.extend(name);
    out.extend(body);
    let crc = crc32(&out[from..]);
    out.extend(crc.to_be_bytes());
}

/// The picture as a PNG, RGB when nothing in it is see-through.
pub fn write(image: &Image) -> (Vec<u8>, Made) {
    let translucent = image.pixels.chunks_exact(4).any(|p| p[3] != 255);
    let channels = if translucent { 4 } else { 3 };
    let mut raw = Vec::with_capacity((image.width * channels + 1) * image.height);
    for row in image.pixels.chunks_exact(image.width * 4) {
        raw.push(0);
        if translucent {
            raw.extend(row);
        } else {
            raw.extend(row.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
        }
    }
    let mut header = vec![];
    header.extend((image.width as u32).to_be_bytes());
    header.extend((image.height as u32).to_be_bytes());
    header.extend([8, if translucent { 6 } else { 2 }, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 4));
    chunk(&mut out, b"IEND", &[]);
    (out, Made { translucent })
}
