//! Affine transforms as 4 by 4 matrices, row by row, applied to column vectors.

pub type M4 = [[f64; 4]; 4];

pub const IDENTITY: M4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

pub fn mul(a: &M4, b: &M4) -> M4 {
    let mut out = [[0.0; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            out[r][c] = (0..4).map(|k| a[r][k] * b[k][c]).sum();
        }
    }
    out
}

/// Twelve numbers: three rows of the basis, then the origin.
pub fn from_rows(n: &[f64]) -> M4 {
    [
        [n[0], n[1], n[2], n[9]],
        [n[3], n[4], n[5], n[10]],
        [n[6], n[7], n[8], n[11]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// From a node's translation, rotation (a quaternion, x y z w) and scale.
pub fn from_trs(t: [f64; 3], q: [f64; 4], s: [f64; 3]) -> M4 {
    let [x, y, z, w] = q;
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut m = IDENTITY;
    for row in 0..3 {
        for col in 0..3 {
            m[row][col] = r[row][col] * s[col];
        }
        m[row][3] = t[row];
    }
    m
}

/// glTF's `matrix`: sixteen numbers, a column at a time.
pub fn from_columns(n: &[f64]) -> M4 {
    let mut m = IDENTITY;
    for c in 0..4 {
        for r in 0..4 {
            m[r][c] = n[c * 4 + r];
        }
    }
    m
}

pub fn to_columns(m: &M4) -> Vec<f64> {
    (0..4).flat_map(|c| (0..4).map(move |r| m[r][c])).collect()
}

pub fn is_identity(m: &M4) -> bool {
    (0..4).all(|r| (0..4).all(|c| (m[r][c] - IDENTITY[r][c]).abs() < 1e-9))
}
