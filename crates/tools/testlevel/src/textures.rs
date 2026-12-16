//! The pictures the level's materials are made of, drawn here: for each kind of surface a base colour, a normal map and a
//! picture of how rough, how metal and how much in a cavity each point is. They tile, so that a small picture covers a floor that goes to
//! the horizon, and every number in them comes from noise and shapes, so the same ones are drawn each time.
//!
//! Each surface is first a height, a colour, a roughness, a metalness and an occlusion at every pixel; the normal map is the slope of
//! the heights, which is why the bumps and the shading agree. The pictures are as glTF has them: the colour in sRGB, the
//! normal's green up, and roughness in green and metalness in blue of the one picture, occlusion in its red.

use std::path::Path;

/// One surface's pictures, `size` pixels each way, which cover `metres` of it each way.
pub struct Set {
    pub name: &'static str,
    pub size: usize,
    pub metres: f32,
    pub colour: Vec<u8>,
    pub normal: Vec<u8>,
    /// Occlusion, roughness and metalness, in red, green and blue.
    pub surface: Vec<u8>,
    /// How high each pixel is, white the face and black `depth` metres in from it, in red (and blue), and which stone it is in green (`Texel::stone`), for a surface
    /// whose bumps are deep enough to be looked into (parallax occlusion mapping): none for the rest, whose normal map is enough.
    pub height: Option<Vec<u8>>,
    pub depth: f32,
}

/// What each pixel of a surface is before it is turned into pictures.
struct Texel {
    /// Linear colour.
    colour: [f32; 3],
    /// How high, in metres of the picture's size's hundredth: only differences matter.
    height: f32,
    roughness: f32,
    metal: f32,
    /// 1 for open, down to 0 in a crack.
    occlusion: f32,
}

/// A number from 0 to 1 from three whole numbers, always the same: what a lattice point of the noise is.
fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d) ^ (y as u32).wrapping_mul(0x1656_67b1) ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (h & 0xff_ffff) as f32 / 0x100_0000 as f32
}

/// Smooth noise from 0 to 1 over `cells` by `cells`, `x` and `y` from 0 to 1 across the picture, which wraps: the cell after the
/// last is the first, so the picture tiles.
fn noise(x: f32, y: f32, cells_x: i32, cells_y: i32, seed: u32) -> f32 {
    let (fx, fy) = (x * cells_x as f32, y * cells_y as f32);
    let (ix, iy) = (fx.floor() as i32, fy.floor() as i32);
    let (tx, ty) = (fx - ix as f32, fy - iy as f32);
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let at = |dx: i32, dy: i32| hash((ix + dx).rem_euclid(cells_x), (iy + dy).rem_euclid(cells_y), seed);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * smooth(tx);
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * smooth(tx);
    top + (bottom - top) * smooth(ty)
}

/// Noise of several sizes, each half as strong as the one before: from 0 to 1, mostly near the middle.
fn fbm(x: f32, y: f32, cells_x: i32, cells_y: i32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut strength, mut total) = (0.0, 1.0, 0.0);
    for o in 0..octaves {
        let scale = 1 << o;
        sum += strength * noise(x, y, cells_x * scale, cells_y * scale, seed + o);
        total += strength;
        strength *= 0.5;
    }
    sum / total
}

/// `x` from 0 to 1, as a pixel's place along a repeat of `n`: how far it is from the nearest edge, 0 at one, 0.5 in the middle.
fn edge_distance(x: f32, n: f32) -> f32 {
    let f = (x * n).rem_euclid(1.0);
    f.min(1.0 - f)
}

/// A colour in linear light, as the byte the screen takes: sRGB.
fn srgb(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let encoded = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (encoded * 255.0 + 0.5) as u8
}

fn byte(unit: f32) -> u8 {
    (unit.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// The three pictures of a surface of `size` pixels, `metres` across, where `texel` says what each pixel is, given its place from 0 to 1.
fn draw(name: &'static str, size: usize, metres: f32, strength: f32, texel: impl Fn(f32, f32) -> Texel) -> Set {
    let at = |x: usize, y: usize| texel((x % size) as f32 / size as f32, (y % size) as f32 / size as f32);
    let heights: Vec<f32> = (0..size * size).map(|i| at(i % size, i / size).height).collect();
    // The height at a pixel, the picture wrapping round, so the normal map tiles as the colour does.
    let height = |x: i32, y: i32| heights[y.rem_euclid(size as i32) as usize * size + x.rem_euclid(size as i32) as usize];
    let (mut colour, mut normal, mut surface) = (Vec::new(), Vec::new(), Vec::new());
    for y in 0..size {
        for x in 0..size {
            let t = at(x, y);
            colour.extend(t.colour.map(srgb));
            surface.extend([byte(t.occlusion), byte(t.roughness), byte(t.metal)]);
            // The slope across and down the picture: a pixel is `metres / size` wide, and `strength` is how steep a height of 1 is.
            let (xi, yi) = (x as i32, y as i32);
            let across = (height(xi + 1, yi) - height(xi - 1, yi)) * strength;
            let down = (height(xi, yi + 1) - height(xi, yi - 1)) * strength;
            // Green is up the picture, which is back from down.
            let n = [-across, down, 1.0];
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            normal.extend(n.map(|c| byte(c / length * 0.5 + 0.5)));
        }
    }
    Set { name, size, metres, colour, normal, surface, height: None, depth: 0.0 }
}




/// Concrete tiles a metre square, their joints sunk, lighter and darker ones in a checker so that a size can be read off them. Two metres
/// across: two tiles by two.
fn floor() -> Set {
    draw("floor", 512, 2.0, 6.0, |x, y| {
        let blotches = fbm(x, y, 4, 4, 5, 1);
        let grit = noise(x, y, 128, 128, 2);
        let tile = ((x * 2.0) as i32 + (y * 2.0) as i32) % 2;
        let tint = if tile == 0 { 0.30 } else { 0.21 };
        let joint = (edge_distance(x, 2.0).min(edge_distance(y, 2.0)) * 512.0 / 2.0 < 2.5) as i32 as f32;
        let shade = tint * (0.8 + 0.5 * blotches) * (0.94 + 0.12 * grit);
        Texel {
            colour: [shade * 1.0, shade * 0.99, shade * 0.96].map(|c| c * (1.0 - 0.7 * joint)),
            height: -joint * 1.4 + 0.5 * grit + 0.8 * blotches,
            roughness: (0.72 + 0.2 * blotches + 0.08 * grit).min(1.0) * (1.0 - 0.1 * joint) + 0.1 * joint,
            metal: 0.0,
            occlusion: 1.0 - 0.7 * joint,
        }
    })
}

/// Ribs across a ramp, painted: a metre across, eight ribs. The paint is white here and a colour in the material, with chips where it is worn
/// and bare concrete shows.
fn painted_ribs() -> Set {
    draw("paint", 256, 1.0, 2.5, |x, y| {
        let rib = (std::f32::consts::TAU * x * 8.0).cos() * 0.5 + 0.5;
        let blotches = fbm(x, y, 3, 3, 5, 11);
        let grit = noise(x, y, 96, 96, 12);
        let worn = ((fbm(x, y, 6, 6, 4, 13) - 0.62) * 8.0).clamp(0.0, 1.0) * rib;
        let paint = 0.78 * (0.9 + 0.2 * blotches) * (0.96 + 0.08 * grit);
        let concrete = 0.2 * (0.8 + 0.4 * grit);
        let shade = paint + (concrete - paint) * worn;
        Texel {
            colour: [shade, shade, shade],
            height: rib * 1.6 + grit * 0.3,
            roughness: 0.55 + 0.25 * worn + 0.1 * blotches,
            metal: 0.0,
            occlusion: 0.65 + 0.35 * rib,
        }
    })
}

/// Steel tread plate: lugs in a diamond, half a metre across, scuffed bright where they've been walked on.
fn tread_plate() -> Set {
    draw("steel", 256, 0.5, 3.0, |x, y| {
        // Lugs in cells of 1/4 of the picture, each turned a quarter the other way from the next, a rounded bar.
        let (cell_x, cell_y) = ((x * 4.0).floor() as i32, (y * 4.0).floor() as i32);
        let (fx, fy) = ((x * 4.0).fract() - 0.5, (y * 4.0).fract() - 0.5);
        let turned = (cell_x + cell_y) % 2 == 0;
        let (along, across) = if turned { ((fx + fy) * 0.7071, (fx - fy) * 0.7071) } else { ((fx - fy) * 0.7071, (fx + fy) * 0.7071) };
        let reach = (along / 0.32).powi(2) + (across / 0.09).powi(2);
        let lug = (1.0 - reach).clamp(0.0, 1.0).sqrt();
        let scratches = noise(x, y, 4, 96, 21) * noise(x, y, 80, 3, 22);
        let grain = noise(x, y, 64, 64, 23);
        let metal_shade = 0.62 * (0.86 + 0.14 * grain) * (1.0 + 0.4 * lug * scratches);
        Texel {
            colour: [metal_shade; 3],
            height: lug * 2.0 + 0.1 * grain,
            roughness: (0.5 - 0.15 * lug + 0.2 * scratches + 0.05 * grain).clamp(0.2, 1.0),
            metal: 1.0,
            occlusion: 0.55 + 0.45 * lug.max(0.0).sqrt(),
        }
    })
}

/// Boards of wood a fifth of a metre wide, five to a picture, each its own shade, with a gap between them and the grain along them.
fn planks() -> Set {
    draw("wood", 256, 1.0, 2.0, |x, y| {
        let plank = (y * 5.0).floor() as i32;
        let shade = 0.7 + 0.6 * hash(plank, 7, 31);
        let grain = fbm(x, y, 2, 40, 4, 32 + plank as u32 % 3);
        let rings = ((grain * 14.0).sin() * 0.5 + 0.5) * 0.35;
        let gap = (edge_distance(y, 5.0) * 256.0 / 5.0 < 1.5) as i32 as f32;
        let end_joint = ((x - 0.37 - 0.3 * hash(plank, 9, 33)).abs() * 256.0 < 1.2) as i32 as f32;
        let sunk = gap.max(end_joint);
        let wood = 0.30 * shade * (0.75 + 0.5 * grain) * (1.0 - 0.25 * rings);
        Texel {
            colour: [wood * 1.0, wood * 0.62, wood * 0.34].map(|c| c * (1.0 - 0.8 * sunk)),
            height: -sunk * 1.6 + grain * 0.6,
            roughness: 0.5 + 0.2 * grain + 0.3 * sunk,
            metal: 0.0,
            occlusion: 1.0 - 0.8 * sunk,
        }
    })
}

/// Concrete poured against boards: a seam every quarter of a metre, pits, and blotches of damp and dry. A metre across.
fn board_concrete() -> Set {
    draw("concrete", 256, 1.0, 3.0, |x, y| {
        let blotches = fbm(x, y, 3, 3, 5, 41);
        let grit = noise(x, y, 96, 96, 42);
        let streaks = noise(x, y, 2, 24, 43);
        let seam = (edge_distance(y, 4.0) * 256.0 / 4.0 < 1.2) as i32 as f32;
        let pit = ((noise(x, y, 40, 40, 44) - 0.82) * 12.0).clamp(0.0, 1.0);
        let shade = 0.36 * (0.7 + 0.6 * blotches) * (0.92 + 0.16 * grit) * (0.92 + 0.12 * streaks) * (1.0 - 0.6 * pit);
        Texel {
            colour: [shade, shade * 1.0, shade * 1.02].map(|c| c * (1.0 - 0.5 * seam)),
            height: -seam * 1.2 - pit * 1.5 + grit * 0.5 + streaks * 0.3,
            roughness: (0.86 + 0.1 * grit - 0.15 * blotches).clamp(0.4, 1.0),
            metal: 0.0,
            occlusion: 1.0 - 0.6 * seam - 0.5 * pit,
        }
    })
}










/// Every surface of the level, in the order the materials take them.
pub fn all() -> Vec<Set> {
    vec![floor(), painted_ribs(), tread_plate(), planks(), board_concrete()]
}


/// A picture of `size` by `size` pixels of three bytes each, as a PNG, its pixels deflated.
pub fn png(size: usize, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(size * (size * 3 + 1));
    for row in rgb.chunks(size * 3) {
        raw.push(0);
        raw.extend(row);
    }
    let crc = |bytes: &[u8]| {
        let mut crc = 0xffff_ffffu32;
        for &b in bytes {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
            }
        }
        !crc
    };
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        png.extend((data.len() as u32).to_be_bytes());
        let body: Vec<u8> = kind.iter().chain(data).copied().collect();
        png.extend(&body);
        png.extend(crc(&body).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend((size as u32).to_be_bytes());
    header.extend((size as u32).to_be_bytes());
    // 8 bits, colour (2), the one way of deflating, no filter, no interlace.
    header.extend([8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 9));
    chunk(b"IEND", &[]);
    png
}

/// Writes each set's three pictures into `folder`: `<name>_colour.png`, `<name>_normal.png` and `<name>_surface.png`, and `<name>_height.png` if it has heights.
pub fn write(folder: &Path, sets: &[Set]) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for set in sets {
        for (kind, pixels) in [("colour", &set.colour), ("normal", &set.normal), ("surface", &set.surface)] {
            std::fs::write(folder.join(format!("{}_{kind}.png", set.name)), png(set.size, pixels))?;
        }
        if let Some(height) = &set.height {
            std::fs::write(folder.join(format!("{}_height.png", set.name)), png(set.size, height))?;
        }
    }
    Ok(())
}
