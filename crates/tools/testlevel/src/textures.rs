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
    /// Which stone of a surface of stones this is, a number from a little over 0 to 1 that the stones next to it don't share; 0 for the joints between them and
    /// for a surface that isn't of stones. Kept in the height picture's green, for a renderer to shade each stone differently (`SOM_materials_height`'s `variation`).
    stone: f32,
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

/// `draw`, for a surface whose heights go from 0 to 1 and are `depth` metres deep: its normal map as steep as the heights are, and the heights kept too.
fn draw_deep(name: &'static str, size: usize, metres: f32, depth: f32, texel: impl Fn(f32, f32) -> Texel + Copy) -> Set {
    // A slope is taken over two pixels, each `metres / size` across.
    let mut set = draw(name, size, metres, depth * size as f32 / (2.0 * metres), texel);
    let at = |x: usize, y: usize| texel(x as f32 / size as f32, y as f32 / size as f32);
    let height = (0..size * size)
        .flat_map(|i| {
            let t = at(i % size, i / size);
            [byte(t.height), byte(t.stone), byte(t.height)]
        })
        .collect();
    set.height = Some(height);
    set.depth = depth;
    set
}

/// How wide a castle's stone is and how high a course of them, in metres, and how wide the mortar between them.
const STONE: f32 = 0.8;
const COURSE: f32 = 0.4;
const MORTAR: f32 = 0.02;
/// How far in the mortar is from the stones' faces: what the stones are looked into by.
const STONE_DEPTH: f32 = 0.06;

/// The castle's walls of one stone or another: `shade` how light it is (0.125 for the grey of the walls) and `warm` how yellow (0.5 for them), `name` the pictures'.
/// A castle's wall of dressed stone, 3.2 metres across: courses of stones 40 centimetres high, each half a stone along from the one below, every stone
/// its own shade and wear, the edges chipped and rounded, sunk mortar between them. Its heights go from the mortar, 0, to the stones' faces, near 1.
fn coursed(name: &'static str, shade: f32, warm: f32) -> Set {
    const METRES: f32 = 3.2;
    draw_deep(name, 1024, METRES, STONE_DEPTH, |x, y| {
        let (mx, my) = (x * METRES, y * METRES);
        let course = (my / COURSE).floor() as i32;
        let shift = if course % 2 == 0 { 0.0 } else { STONE / 2.0 };
        // Stones in a course are a little longer or shorter than each other, the joints moved along by up to a fifth of a stone.
        let per_course = (METRES / STONE) as i32;
        let along = mx + shift;
        let slot = (along / STONE).floor() as i32;
        let joint_moved = |s: i32| (hash(s.rem_euclid(per_course), course.rem_euclid(8), 51) - 0.5) * STONE * 0.4;
        // The joint at a slot's start is moved either way, so the stone a pixel is in is the slot's, the one before or the one after.
        let joint = |s: i32| s as f32 * STONE + joint_moved(s);
        let stone = if along < joint(slot) { slot - 1 } else if along >= joint(slot + 1) { slot + 1 } else { slot };
        let (left, right) = (joint(stone), joint(stone + 1));
        let id = (stone.rem_euclid(per_course), course.rem_euclid(8));
        let (top, bottom) = (course as f32 * COURSE, (course + 1) as f32 * COURSE);
        // How far in from the stone's nearest edge, in metres, with the edge wandering a little and chipped here and there.
        let wander = (noise(x, y, 64, 64, 52) - 0.5) * 0.012;
        let chips = ((noise(x, y, 48, 48, 53) - 0.7) * 5.0).clamp(0.0, 1.0) * 0.03;
        let inside = (along - left).min(right - along).min(my - top).min(bottom - my) - MORTAR / 2.0 + wander - chips;
        // The face's edge rounds over three centimetres and the face swells a little to its middle; it is weathered, pitted, and tilts a little, as a
        // stone set by hand does.
        let rounded = (inside / 0.018).clamp(0.0, 1.0);
        let edge = 1.0 - (1.0 - rounded) * (1.0 - rounded);
        let swell = (inside / 0.12).clamp(0.0, 1.0).sqrt();
        // Chisel-dressed: broad facets, then finer tooling over them.
        let face = 0.65 * fbm(x, y, 8, 8, 3, 54) + 0.35 * fbm(x, y, 40, 40, 3, 65);
        let pits = ((fbm(x, y, 28, 28, 3, 55) - 0.72) * 9.0).clamp(0.0, 1.0);
        let tilt = (hash(id.0, id.1, 56) - 0.5) * 0.15 * ((along - left) / (right - left) - 0.5) + (hash(id.0, id.1, 57) - 0.5) * 0.15 * ((my - top) / COURSE - 0.5);
        let stone_height = (0.62 + 0.1 * swell + 0.45 * (face - 0.5) - 0.1 * pits + tilt + 0.08 * hash(id.0, id.1, 58)).clamp(0.3, 1.0);
        let mortar = inside <= 0.0;
        let mortar_height = 0.08 + 0.1 * noise(x, y, 96, 96, 59);
        let height = if mortar { mortar_height } else { mortar_height + (stone_height - mortar_height) * edge };
        // Colour: a middling grey, greener with damp near the bottom of the course; the mortar a pale sandy grey. Each stone's own shade is the renderer's, by which stone
        // it is (`stone`) and which repeat of the picture, so that the shades don't repeat as the picture does.
        let damp = ((my - top) / COURSE).clamp(0.0, 1.0).powi(2) * fbm(x, y, 6, 6, 3, 62);
        let grain = (0.6 + 0.8 * face - 0.2 * pits) * (0.8 + 0.4 * fbm(x, y, 3, 3, 3, 64));
        let stone_colour = [shade * (0.95 + 0.15 * warm) * grain * (1.0 - 0.3 * damp), shade * (0.92 + 0.06 * warm) * grain * (1.0 - 0.15 * damp), shade * (0.85 - 0.05 * warm) * grain * (1.0 - 0.3 * damp)];
        let mortar_colour = [0.11, 0.1, 0.085].map(|c| c * (0.7 + 0.5 * fbm(x, y, 64, 64, 3, 63)));
        let blend = if mortar { 0.0 } else { edge.min(1.0) };
        let colour = [0, 1, 2].map(|k| mortar_colour[k] + (stone_colour[k] - mortar_colour[k]) * blend);
        Texel {
            colour,
            height,
            roughness: if mortar { 0.95 } else { (0.72 + 0.2 * pits - 0.15 * face + 0.1 * damp).clamp(0.45, 1.0) },
            metal: 0.0,
            occlusion: if mortar { 0.45 } else { (0.55 + 0.45 * edge) * (1.0 - 0.4 * pits) },
            stone: if mortar { 0.0 } else { 0.05 + 0.95 * hash(id.0, id.1, 60) },
        }
    })
}

/// The face of one stone, with no joints, courses or mortar: chisel-dressed, broad facets with finer tooling over them, pitted, and damp in patches, in the colours of `coursed`'s stone of
/// the same `shade` and `warm`. What a look that lays its own stones (`rndr::gbuffer::tiled`) fills each with, from a place of the stone's own. A metre across.
fn stone_face(name: &'static str, shade: f32, warm: f32) -> Set {
    draw_deep(name, 512, 1.0, STONE_DEPTH, |x, y| {
        let face = 0.65 * fbm(x, y, 3, 3, 3, 54) + 0.35 * fbm(x, y, 14, 14, 3, 65);
        let pits = ((fbm(x, y, 10, 10, 3, 55) - 0.72) * 9.0).clamp(0.0, 1.0);
        let damp = ((fbm(x, y, 2, 2, 3, 62) - 0.55) * 3.0).clamp(0.0, 1.0);
        let grain = (0.6 + 0.8 * face - 0.2 * pits) * (0.8 + 0.4 * fbm(x, y, 1, 1, 3, 64));
        Texel {
            colour: [shade * (0.95 + 0.15 * warm) * grain * (1.0 - 0.3 * damp), shade * (0.92 + 0.06 * warm) * grain * (1.0 - 0.15 * damp), shade * (0.85 - 0.05 * warm) * grain * (1.0 - 0.3 * damp)],
            height: (0.62 + 0.45 * (face - 0.5) - 0.1 * pits).clamp(0.3, 1.0),
            roughness: (0.72 + 0.2 * pits - 0.15 * face + 0.1 * damp).clamp(0.45, 1.0),
            metal: 0.0,
            occlusion: 1.0 - 0.4 * pits,
            stone: 0.0,
        }
    })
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
            stone: 0.0,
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
            stone: 0.0,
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
            stone: 0.0,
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
            stone: 0.0,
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
            stone: 0.0,
        }
    })
}

/// The face of a dressed stone: limestone tooled flat with a claw chisel, its marks in bands across it, pale and a little warm, worn at random. No joints: each stone
/// is a block of its own (`masonry`'s quoins, merlons and the stones round a gate, its string courses and copings), and a block is shaded by its corners' colour. 1.6 metres across.
fn ashlar() -> Set {
    const METRES: f32 = 1.6;
    draw_deep("ashlar", 512, METRES, 0.006, |x, y| {
        let broad = fbm(x, y, 4, 4, 4, 71);
        // The chisel's strokes, slanting, in bands a few centimetres wide.
        let band = (y * 40.0 + 0.6 * fbm(x, y, 6, 6, 2, 72)).floor() as i32;
        let slant = if band % 2 == 0 { 1.0 } else { -1.0 };
        let strokes = ((x * 320.0 + slant * y * 160.0 + 7.0 * hash(band, 0, 73)) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
        let fine = noise(x, y, 160, 160, 74);
        let wear = ((fbm(x, y, 10, 10, 3, 75) - 0.6) * 5.0).clamp(0.0, 1.0);
        let pits = ((fbm(x, y, 40, 40, 3, 76) - 0.74) * 10.0).clamp(0.0, 1.0);
        let height = (0.7 + 0.12 * (broad - 0.5) + 0.08 * strokes * (1.0 - wear) + 0.04 * fine - 0.25 * pits).clamp(0.0, 1.0);
        let shade = 0.19 * (0.85 + 0.3 * broad) * (0.94 + 0.08 * strokes) * (1.0 - 0.35 * pits) * (1.0 - 0.15 * wear);
        Texel {
            colour: [shade * 1.0, shade * 0.94, shade * 0.84],
            height,
            roughness: (0.62 + 0.15 * fine + 0.2 * pits - 0.1 * wear).clamp(0.4, 1.0),
            metal: 0.0,
            occlusion: 1.0 - 0.5 * pits,
            stone: 0.0,
        }
    })
}

/// How far apart cobbles are, near enough, and how wide the sand between them.
const COBBLE: f32 = 0.15;
const SAND: f32 = 0.012;

/// Cobbles: rounded stones from a river, each its own size and shape (the cells of a jittered grid, Voronoi's), domed, set in sand. Each is a stone the renderer
/// shades of its own (`stone`). 2.4 metres across.
fn cobbles() -> Set {
    const METRES: f32 = 2.4;
    let cells = (METRES / COBBLE).round() as i32;
    // Where the stone of each cell is: somewhere in it, away from its edges.
    let centre = move |cx: i32, cy: i32| {
        let (wx, wy) = (cx.rem_euclid(cells), cy.rem_euclid(cells));
        (cx as f32 + 0.2 + 0.6 * hash(wx, wy, 81), cy as f32 + 0.2 + 0.6 * hash(wx, wy, 82))
    };
    draw_deep("cobbles", 1024, METRES, 0.05, move |x, y| {
        let (px, py) = (x * cells as f32, y * cells as f32);
        let (ix, iy) = (px.floor() as i32, py.floor() as i32);
        // The nearest stone's centre and the next nearest's: how far in from the edge between them is half the difference.
        let (mut first, mut second, mut nearest) = (f32::MAX, f32::MAX, (0, 0));
        for dy in -2..=2 {
            for dx in -2..=2 {
                let (cx, cy) = (ix + dx, iy + dy);
                let (sx, sy) = centre(cx, cy);
                let d = ((px - sx).powi(2) + (py - sy).powi(2)).sqrt();
                if d < first {
                    second = first;
                    first = d;
                    nearest = (cx.rem_euclid(cells), cy.rem_euclid(cells));
                } else if d < second {
                    second = d;
                }
            }
        }
        let wander = (noise(x, y, 96, 96, 83) - 0.5) * 0.006;
        let inside = (second - first) * 0.5 * COBBLE - SAND / 2.0 + wander;
        let sand = inside <= 0.0;
        // Domed: steep at the edge, flat on top, some stones standing higher than others, worn smooth.
        let dome = (inside / 0.05).clamp(0.0, 1.0);
        let round = 1.0 - (1.0 - dome).powi(3);
        let lump = fbm(x, y, 24, 24, 3, 84);
        let stone_height = 0.45 + 0.4 * round + 0.12 * hash(nearest.0, nearest.1, 85) + 0.06 * (lump - 0.5);
        let sand_height = 0.05 + 0.1 * noise(x, y, 160, 160, 86);
        let height = if sand { sand_height } else { sand_height.max(stone_height * round.max(0.2)) };
        let grain = (0.8 + 0.4 * lump) * (0.92 + 0.12 * noise(x, y, 200, 200, 87));
        let shade = 0.11 * grain;
        let stone_colour = [shade * 1.02, shade, shade * 0.94];
        let sand_colour = [0.16, 0.14, 0.105].map(|c| c * (0.75 + 0.5 * fbm(x, y, 48, 48, 3, 88)));
        let blend = if sand { 0.0 } else { (round * 1.5).min(1.0) };
        Texel {
            colour: [0, 1, 2].map(|k| sand_colour[k] + (stone_colour[k] - sand_colour[k]) * blend),
            height,
            roughness: if sand { 0.95 } else { (0.55 + 0.25 * (1.0 - round) + 0.1 * lump).clamp(0.35, 1.0) },
            metal: 0.0,
            occlusion: if sand { 0.5 } else { 0.55 + 0.45 * round },
            stone: if sand { 0.0 } else { 0.05 + 0.95 * hash(nearest.0, nearest.1, 89) },
        }
    })
}

/// Rubble: stones laid as they came, of no course, each its own size and angle (the cells of a jittered grid, Voronoi's, long across), their faces rough and nearly flat, set in
/// wide mortar. Each is a stone the renderer shades of its own (`stone`). 2.4 metres across.
fn rubble() -> Set {
    const METRES: f32 = 2.4;
    const CELL: f32 = 0.35;
    const GAP: f32 = 0.045;
    // Six cells across and eight up: 40 centimetres by 30, whole ones, so that it repeats.
    let (cells, rows) = (6, 8);
    let centre = move |cx: i32, cy: i32| {
        let (wx, wy) = (cx.rem_euclid(cells), cy.rem_euclid(rows));
        (cx as f32 + 0.15 + 0.7 * hash(wx, wy, 101), cy as f32 + 0.15 + 0.7 * hash(wx, wy, 102))
    };
    draw_deep("rubble", 1024, METRES, 0.07, move |x, y| {
                let (px, py) = (x * cells as f32, y * rows as f32);
        let (ix, iy) = (px.floor() as i32, py.floor() as i32);
        let (mut first, mut second, mut nearest) = (f32::MAX, f32::MAX, (0, 0));
        for dy in -2..=2 {
            for dx in -2..=2 {
                let (cx, cy) = (ix + dx, iy + dy);
                let (sx, sy) = centre(cx, cy);
                let d = ((px - sx).powi(2) + (py - sy).powi(2)).sqrt();
                if d < first {
                    second = first;
                    first = d;
                    nearest = (cx.rem_euclid(cells), cy.rem_euclid(rows));
                } else if d < second {
                    second = d;
                }
            }
        }
        let wander = (noise(x, y, 80, 80, 103) - 0.5) * 0.02;
        let inside = (second - first) * 0.5 * CELL - GAP / 2.0 + wander;
        let mortar = inside <= 0.0;
        // Nearly flat on top, the edge rounded off a little, hacked about by fine and coarse noise, some stones standing proud.
        let rounded = (inside / 0.03).clamp(0.0, 1.0);
        let face = 0.6 * fbm(x, y, 10, 10, 3, 104) + 0.4 * fbm(x, y, 44, 44, 3, 105);
        let mortar_height = 0.06 + 0.1 * noise(x, y, 120, 120, 106);
        let stone_height = 0.5 + 0.25 * hash(nearest.0, nearest.1, 107) + 0.3 * (face - 0.5) + 0.1 * rounded;
        let height = if mortar { mortar_height } else { mortar_height + (stone_height - mortar_height) * rounded.max(0.3) };
        let grain = (0.7 + 0.6 * face) * (0.85 + 0.3 * noise(x, y, 160, 160, 108));
        let shade = 0.1 * grain;
        let stone_colour = [shade * 1.06, shade * 0.98, shade * 0.86];
        let mortar_colour = [0.12, 0.105, 0.085].map(|c| c * (0.7 + 0.5 * fbm(x, y, 64, 64, 3, 109)));
        let blend = if mortar { 0.0 } else { rounded.min(1.0) };
        Texel {
            colour: [0, 1, 2].map(|k| mortar_colour[k] + (stone_colour[k] - mortar_colour[k]) * blend),
            height,
            roughness: if mortar { 0.95 } else { (0.8 + 0.15 * face).clamp(0.5, 1.0) },
            metal: 0.0,
            occlusion: if mortar { 0.4 } else { 0.6 + 0.4 * rounded },
            stone: if mortar { 0.0 } else { 0.05 + 0.95 * hash(nearest.0, nearest.1, 110) },
        }
    })
}

/// Lime mortar: pale, sandy and rough, grainy where it has crumbled, a metre across. What is laid between and under stones.
fn mortar() -> Set {
    const METRES: f32 = 1.0;
    draw_deep("mortar", 512, METRES, 0.01, |x, y| {
        let grain = fbm(x, y, 40, 40, 3, 111);
        let fine = noise(x, y, 200, 200, 112);
        let crumble = ((fbm(x, y, 12, 12, 3, 113) - 0.6) * 4.0).clamp(0.0, 1.0);
        let shade = 0.1 * (0.75 + 0.5 * grain) * (0.9 + 0.2 * fine);
        Texel {
            colour: [shade * 1.1, shade, shade * 0.78].map(|c| c * (1.0 - 0.25 * crumble)),
            height: 0.55 + 0.25 * (grain - 0.5) + 0.1 * (fine - 0.5) - 0.3 * crumble,
            roughness: 0.95,
            metal: 0.0,
            occlusion: 0.8 + 0.2 * (1.0 - crumble),
            stone: 0.0,
        }
    })
}

/// Timber for a gate: dark oak, the grain running up a metre, which is a plank's length in the picture, with knots and the fine splits of old wood, weathered grey in places. A metre across.
fn timber() -> Set {
    draw_deep("timber", 512, 1.0, 0.008, |x, y| {
        // Long along y: many cells across, few up it.
        let grain = fbm(x, y, 48, 3, 4, 121);
        let coarse = fbm(x, y, 10, 2, 3, 122);
        let fine = noise(x, y, 220, 14, 123);
        let split = ((noise(x, y, 60, 4, 124) - 0.86) * 12.0).clamp(0.0, 1.0);
        let knot = ((fbm(x, y, 5, 5, 3, 125) - 0.7) * 9.0).clamp(0.0, 1.0);
        let weather = ((fbm(x, y, 4, 3, 3, 126) - 0.5) * 2.0).clamp(0.0, 1.0);
        let wood = 0.15 * (0.7 + 0.6 * grain) * (0.9 + 0.2 * fine) * (1.0 - 0.45 * split) * (1.0 - 0.35 * knot);
        let grey = 0.8 * weather;
        let base = [wood * 1.0, wood * 0.66, wood * 0.4];
        Texel {
            colour: [0, 1, 2].map(|k| base[k] + (wood * 0.85 - base[k]) * grey),
            height: 0.5 + 0.4 * (grain - 0.5) - 0.6 * split + 0.3 * knot + 0.2 * (coarse - 0.5),
            roughness: (0.75 + 0.2 * fine + 0.15 * weather).clamp(0.4, 1.0),
            metal: 0.0,
            occlusion: 1.0 - 0.7 * split - 0.3 * knot,
            stone: 0.0,
        }
    })
}

/// Wrought iron: near black, hammered, pitted with rust here and there, a half metre across.
fn iron() -> Set {
    draw_deep("iron", 256, 0.5, 0.004, |x, y| {
        let hammer = fbm(x, y, 18, 18, 3, 131);
        let pit = ((noise(x, y, 70, 70, 132) - 0.8) * 8.0).clamp(0.0, 1.0);
        let rust = ((fbm(x, y, 6, 6, 3, 133) - 0.58) * 5.0).clamp(0.0, 1.0);
        let shade = 0.05 * (0.7 + 0.6 * hammer) * (1.0 - 0.5 * pit);
        let metal = [shade * 1.0, shade * 1.03, shade * 1.1];
        let rusty = [0.13, 0.055, 0.025];
        Texel {
            colour: [0, 1, 2].map(|k| metal[k] + (rusty[k] * (0.6 + 0.8 * hammer) - metal[k]) * rust),
            height: 0.5 + 0.4 * (hammer - 0.5) - 0.7 * pit + 0.2 * rust,
            roughness: (0.5 + 0.3 * hammer + 0.35 * rust).clamp(0.3, 1.0),
            metal: 0.85 * (1.0 - rust),
            occlusion: 1.0 - 0.5 * pit,
            stone: 0.0,
        }
    })
}

/// Roof slates: rows of slates a quarter of a metre wide with a fifth of a metre of each showing, every row half a slate along from the one below, each slate its own blue-grey, laid
/// with its lower edge raised over the row under it and sloping up into the shadow of the row over it, a sunk joint between two, and lichen in patches. A metre across: four slates by five
/// rows, the rows running along the picture, the slope up it.
fn slate() -> Set {
    const METRES: f32 = 1.0;
    const WIDE: f32 = 0.25;
    const ROW: f32 = 0.2;
    draw_deep("slate", 512, METRES, 0.02, |x, y| {
        let (mx, my) = (x * METRES, y * METRES);
        let row = (my / ROW).floor() as i32;
        // How far up the slate's showing part this is: 0 at its free edge, to 1 where the row above covers it.
        let local = (my / ROW).fract();
        let shift = if row % 2 == 0 { 0.0 } else { WIDE / 2.0 };
        let along = mx + shift;
        let column = (along / WIDE).floor() as i32;
        let across = (along / WIDE).fract();
        let id = (column.rem_euclid(4), row.rem_euclid(5));
        // How far in from the slate's side, in metres, and the joint between two sunk a little.
        let from_side = across.min(1.0 - across) * WIDE;
        let side = (from_side / 0.006).clamp(0.0, 1.0);
        // The free edge is thick and rounded, and the slate thins up into the shadow of the row over it.
        let lip = (local / 0.06).clamp(0.0, 1.0).sqrt();
        let slope = 1.0 - 0.7 * local.powf(0.7);
        let layers = fbm(x, y, 3, 40, 3, 141);
        let tilt = (hash(id.0, id.1, 142) - 0.5) * 0.2 * (across - 0.5) + (hash(id.0, id.1, 143) - 0.5) * 0.1;
        let height = 0.12 + (0.55 * slope * lip + 0.12 * (layers - 0.5) + tilt) * side;
        let lichen = ((fbm(x, y, 9, 9, 3, 144) - 0.64) * 5.0).clamp(0.0, 1.0) * (0.4 + 0.6 * hash(id.0, id.1, 145));
        let own = 0.75 + 0.5 * hash(id.0, id.1, 146);
        let shade = 0.045 * own * (0.8 + 0.4 * layers) * (0.85 + 0.15 * slope);
        let slate_colour = [shade * 0.9, shade * 1.0, shade * 1.15];
        let lichen_colour = [0.09, 0.1, 0.05];
        let joint = from_side < 0.004;
        Texel {
            colour: if joint { [0.01, 0.01, 0.012] } else { [0, 1, 2].map(|k| slate_colour[k] + (lichen_colour[k] * (0.6 + 0.8 * layers) - slate_colour[k]) * lichen * 0.7) },
            height,
            roughness: if joint { 0.9 } else { (0.45 + 0.25 * layers + 0.3 * lichen).clamp(0.3, 1.0) },
            metal: 0.0,
            occlusion: if joint { 0.3 } else { (0.35 + 0.65 * (1.0 - local.powi(2))) * side.max(0.6) },
            stone: if joint { 0.0 } else { 0.05 + 0.95 * hash(id.0, id.1, 147) },
        }
    })
}

/// Woven wool for a flag: a plain weave of threads a hundred and twenty to the metre, over and under, each thread a little thicker or thinner along it, the cloth pale (a flag's colour is its
/// dye, which is laid over it) and darker where it has faded and frayed in patches. A half metre across.
fn cloth() -> Set {
    const THREADS: f32 = 60.0;
    draw_deep("cloth", 256, 0.5, 0.002, |x, y| {
        let (u, v) = (x * THREADS, y * THREADS);
        let (along, up) = (u.fract(), v.fract());
        // Which thread is over: the warp where the two are even together, the weft where they are not.
        let warp_over = ((u.floor() as i32 + v.floor() as i32) % 2) == 0;
        let rise = |t: f32| (t * std::f32::consts::PI).sin();
        let over = if warp_over { rise(along) } else { rise(up) };
        let slub = noise(x, y, 60, 3, 151);
        let wear = ((fbm(x, y, 5, 5, 3, 152) - 0.6) * 4.0).clamp(0.0, 1.0);
        let shade = 0.62 * (0.85 + 0.15 * over) * (0.92 + 0.16 * slub) * (1.0 - 0.25 * wear);
        Texel {
            colour: [shade * 1.02, shade, shade * 0.93],
            height: 0.3 + 0.5 * over + 0.1 * slub,
            roughness: 0.95,
            metal: 0.0,
            occlusion: 0.75 + 0.25 * over,
            stone: 0.0,
        }
    })
}

/// Every surface of the level, in the order the materials take them.
pub fn all() -> Vec<Set> {
    vec![floor(), painted_ribs(), tread_plate(), planks(), board_concrete()]
}

/// The surfaces the level's castle is built of, which the level's file doesn't use: the walls' coursed stone, in the grey of the walls, the pale limestone of the parapets and the
/// dark plinth, rubble for the faces nobody sees much of, the dressed stone of the details, and the cobbles of the ground. Written beside the others.
pub fn castle() -> Vec<Set> {
    vec![stone_face("stone_face", 0.125, 0.5), coursed("stone", 0.125, 0.5), coursed("limestone", 0.2, 0.9), coursed("plinth", 0.07, 0.2), rubble(), mortar(), timber(), iron(), slate(), cloth(), ashlar(), cobbles()]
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
