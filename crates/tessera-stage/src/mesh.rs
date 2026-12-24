//! A few meshes the staging needs.

/// `0xRRGGBB` as three numbers from 0 to 1, as written (sRGB).
pub(crate) fn rgb(c: u32) -> [f32; 3] {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

pub(crate) fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// A unit icosphere: the icosahedron with every triangle split in four `detail` times, so detail 1
/// has 80 triangles. Positions only, three per triangle (flat shading takes the normals from them).
pub fn icosphere(detail: u32) -> Vec<[f32; 3]> {
    let t = (1.0 + 5f64.sqrt()) / 2.0;
    let raw = [
        [-1.0, t, 0.0], [1.0, t, 0.0], [-1.0, -t, 0.0], [1.0, -t, 0.0],
        [0.0, -1.0, t], [0.0, 1.0, t], [0.0, -1.0, -t], [0.0, 1.0, -t],
        [t, 0.0, -1.0], [t, 0.0, 1.0], [-t, 0.0, -1.0], [-t, 0.0, 1.0],
    ];
    let norm = |v: [f64; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let v: Vec<[f64; 3]> = raw.iter().map(|p| norm(*p)).collect();
    let faces: [[usize; 3]; 20] = [
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    let mut tris: Vec<[[f64; 3]; 3]> = faces.iter().map(|f| [v[f[0]], v[f[1]], v[f[2]]]).collect();
    for _ in 0..detail {
        let mut next = Vec::with_capacity(tris.len() * 4);
        for [a, b, c] in tris {
            let mid = |p: [f64; 3], q: [f64; 3]| norm([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0]);
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            next.extend_from_slice(&[[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        tris = next;
    }
    tris.into_iter().flatten().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect()
}

/// A solid's mesh: triangles with a normal per vertex.
#[derive(Debug, Clone, Default)]
pub struct SolidMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
}

impl SolidMesh {
    /// Like `tri`, for triangles written clockwise seen from outside.
    fn tri_ccw(&mut self, p: [[f32; 3]; 3], n: [[f32; 3]; 3]) {
        self.tri([p[0], p[2], p[1]], [n[0], n[2], n[1]]);
    }

    fn tri(&mut self, p: [[f32; 3]; 3], n: [[f32; 3]; 3]) {
        self.positions.extend_from_slice(&p);
        self.normals.extend_from_slice(&n);
    }
}

/// The unit mesh of a shape, centred on the origin, `[-0.5, 0.5]` on every axis (a cylinder or cone
/// is 0.5 in radius and 1 long along Y).
pub fn solid_mesh(shape: crate::state::SolidShape, segments: usize) -> SolidMesh {
    use crate::state::SolidShape::*;
    let mut m = SolidMesh::default();
    match shape {
        Box => {
            // (normal, u axis, v axis) of each face.
            let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
                ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
                ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
                ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
                ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            ];
            for (n, u, v) in faces {
                let corner = |a: f32, b: f32| [0, 1, 2].map(|k| n[k] * 0.5 + u[k] * a * 0.5 + v[k] * b * 0.5);
                let (p0, p1, p2, p3) = (corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0));
                m.tri([p0, p1, p2], [n; 3]);
                m.tri([p0, p2, p3], [n; 3]);
            }
        }
        Sphere => {
            // A UV sphere of radius 0.5 with smooth normals; rings of `segments / 2`, no triangle at the poles that has no area.
            let n = segments.max(6);
            let rings = (n / 2).max(3);
            let at = |i: usize, j: usize| {
                let (u, v) = (std::f32::consts::TAU * i as f32 / n as f32, std::f32::consts::PI * j as f32 / rings as f32);
                let normal = [v.sin() * u.cos(), v.cos(), v.sin() * u.sin()];
                (normal.map(|x| x * 0.5), normal)
            };
            for j in 0..rings {
                for i in 0..n {
                    let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                    if j > 0 {
                        m.tri_ccw([a.0, c.0, b.0], [a.1, c.1, b.1]);
                    }
                    if j + 1 < rings {
                        m.tri_ccw([a.0, d.0, c.0], [a.1, d.1, c.1]);
                    }
                }
            }
        }
        Torus => {
            // Major radius 0.4, tube radius 0.1: 1.0 across, 0.2 thick.
            let (big, small, tube) = (0.4f32, 0.1f32, 12usize);
            let n = segments.max(3);
            let at = |i: usize, j: usize| {
                let (u, v) = (std::f32::consts::TAU * i as f32 / n as f32, std::f32::consts::TAU * j as f32 / tube as f32);
                let w = big + small * v.cos();
                ([w * u.cos(), small * v.sin(), w * u.sin()], [v.cos() * u.cos(), v.sin(), v.cos() * u.sin()])
            };
            for i in 0..n {
                for j in 0..tube {
                    let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                    m.tri_ccw([a.0, b.0, c.0], [a.1, b.1, c.1]);
                    m.tri_ccw([a.0, c.0, d.0], [a.1, c.1, d.1]);
                }
            }
        }
        Cylinder | Cone => {
            let n = segments.max(3);
            let ring = |i: usize| {
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                (a.cos() * 0.5, a.sin() * 0.5, a.cos(), a.sin())
            };
            for i in 0..n {
                let ((x0, z0, c0, s0), (x1, z1, c1, s1)) = (ring(i), ring(i + 1));
                if shape == Cylinder {
                    let (a, b, c, d) = ([x0, -0.5, z0], [x1, -0.5, z1], [x1, 0.5, z1], [x0, 0.5, z0]);
                    let (n0, n1) = ([c0, 0.0, s0], [c1, 0.0, s1]);
                    m.tri_ccw([a, b, c], [n0, n1, n1]);
                    m.tri_ccw([a, c, d], [n0, n1, n0]);
                    m.tri_ccw([[0.0, 0.5, 0.0], d, c], [[0.0, 1.0, 0.0]; 3]);
                } else {
                    // The side slopes: its normal leans up by atan(0.5 / 1).
                    let lean = |c: f32, s: f32| {
                        let k = 1.0 / (1.0f32 + 0.25).sqrt();
                        [c * k, 0.5 * k, s * k]
                    };
                    let apex = [0.0, 0.5, 0.0];
                    let mid = std::f32::consts::TAU * (i as f32 + 0.5) / n as f32;
                    m.tri_ccw([[x0, -0.5, z0], [x1, -0.5, z1], apex], [lean(c0, s0), lean(c1, s1), lean(mid.cos(), mid.sin())]);
                }
                // The base cap (both shapes have one).
                m.tri_ccw([[0.0, -0.5, 0.0], [x1, -0.5, z1], [x0, -0.5, z0]], [[0.0, -1.0, 0.0]; 3]);
            }
        }
    }
    m
}

#[cfg(test)]
mod sphere_tests {
    use super::*;
    use crate::state::SolidShape;

    #[test]
    fn a_sphere_is_closed_round_and_faces_outward() {
        let m = solid_mesh(SolidShape::Sphere, 24);
        assert!(!m.positions.is_empty() && m.positions.len().is_multiple_of(3));
        for p in &m.positions {
            let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            assert!((r - 0.5).abs() < 1e-5, "on the sphere of radius 0.5, got {r}");
        }
        for (t, n) in m.positions.chunks(3).zip(m.normals.chunks(3)) {
            let (e1, e2) = ([t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]], [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]]);
            let face = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            assert!(face.iter().map(|x| x * x).sum::<f32>() > 1e-12, "no triangle without area");
            let c = [(t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][1] + t[1][1] + t[2][1]) / 3.0, (t[0][2] + t[1][2] + t[2][2]) / 3.0];
            assert!(face[0] * c[0] + face[1] * c[1] + face[2] * c[2] > 0.0, "counter-clockwise seen from outside");
            assert!(n[0][0] * t[0][0] + n[0][1] * t[0][1] + n[0][2] * t[0][2] > 0.0, "normal points out");
        }
    }
}
