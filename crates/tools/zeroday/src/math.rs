//! Affine transforms as 4 by 4 matrices, row by row, applied to column vectors.

pub type M4 = [[f64; 4]; 4];
pub type V3 = [f64; 3];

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

pub fn translation(v: V3) -> M4 {
    let mut m = IDENTITY;
    for r in 0..3 {
        m[r][3] = v[r];
    }
    m
}

pub fn scaling(v: V3) -> M4 {
    let mut m = IDENTITY;
    for r in 0..3 {
        m[r][r] = v[r];
    }
    m
}

/// Euler angles in degrees, turned about x first, then y, then z.
pub fn rotation_xyz(degrees: V3) -> M4 {
    let [x, y, z] = degrees.map(f64::to_radians);
    let (sx, cx, sy, cy, sz, cz) = (x.sin(), x.cos(), y.sin(), y.cos(), z.sin(), z.cos());
    let rx = [[1.0, 0.0, 0.0, 0.0], [0.0, cx, -sx, 0.0], [0.0, sx, cx, 0.0], [0.0, 0.0, 0.0, 1.0]];
    let ry = [[cy, 0.0, sy, 0.0], [0.0, 1.0, 0.0, 0.0], [-sy, 0.0, cy, 0.0], [0.0, 0.0, 0.0, 1.0]];
    let rz = [[cz, -sz, 0.0, 0.0], [sz, cz, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    mul(&rz, &mul(&ry, &rx))
}

/// The inverse of a rotation.
pub fn transpose(m: &M4) -> M4 {
    let mut out = IDENTITY;
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = m[c][r];
        }
    }
    out
}

pub fn point(m: &M4, p: V3) -> V3 {
    [0, 1, 2].map(|r| m[r][0] * p[0] + m[r][1] * p[1] + m[r][2] * p[2] + m[r][3])
}

pub fn determinant(m: &M4) -> f64 {
    let a = |r: usize, c: usize| m[r][c];
    a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1)) - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0))
        + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0))
}

/// What a normal is multiplied by: the inverse transpose of the matrix's upper three rows, as rows.
pub fn normal_matrix(m: &M4) -> [[f64; 3]; 3] {
    let a = |r: usize, c: usize| m[r][c];
    let det = determinant(m);
    let inv = if det.abs() < 1e-30 { 0.0 } else { 1.0 / det };
    let mut cof = [[0.0; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
            cof[r][c] = (a(r1, c1) * a(r2, c2) - a(r1, c2) * a(r2, c1)) * inv;
        }
    }
    cof
}

pub fn direction(n: &[[f64; 3]; 3], v: V3) -> V3 {
    let out = [0, 1, 2].map(|r| n[r][0] * v[0] + n[r][1] * v[1] + n[r][2] * v[2]);
    let length = (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt();
    if length < 1e-30 { [0.0, 1.0, 0.0] } else { out.map(|c| c / length) }
}
