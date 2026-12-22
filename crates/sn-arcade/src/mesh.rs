//! Procedural indexed 3D meshes and paired `gl.LINES` wireframe indices.

use crate::math::Vec3;
use crate::protocol::{CmdOp, MeshId, push_f32};
use core::f32::consts::TAU;

/// Interleaved vertex `(px, py, pz, nx, ny, nz)` (24 bytes stride).
pub struct MeshData {
    pub id: MeshId,
    pub verts: Vec<f32>,
    pub tris: Vec<u16>,
    pub lines: Vec<u16>,
}

impl MeshData {
    pub fn vertex_count(&self) -> usize {
        self.verts.len() / 6
    }

    /// Encode this mesh as a `CmdOp::UploadMesh` record.
    pub fn encode_upload(&self, out: &mut Vec<u8>) {
        out.push(CmdOp::UploadMesh as u8);
        out.push(self.id as u8);
        let vc = self.vertex_count() as u16;
        let tc = self.tris.len() as u16;
        let lc = self.lines.len() as u16;
        out.extend_from_slice(&vc.to_le_bytes());
        out.extend_from_slice(&tc.to_le_bytes());
        out.extend_from_slice(&lc.to_le_bytes());
        for &v in &self.verts {
            push_f32(out, v);
        }
        for &i in &self.tris {
            out.extend_from_slice(&i.to_le_bytes());
        }
        for &i in &self.lines {
            out.extend_from_slice(&i.to_le_bytes());
        }
    }
}

fn push_v(verts: &mut Vec<f32>, p: Vec3, n: Vec3) {
    let nn = n.normalize();
    verts.extend_from_slice(&[p.x, p.y, p.z, nn.x, nn.y, nn.z]);
}

fn add_box(
    verts: &mut Vec<f32>,
    tris: &mut Vec<u16>,
    lines: &mut Vec<u16>,
    center: Vec3,
    half: Vec3,
) {
    let (cx, cy, cz) = (center.x, center.y, center.z);
    let (hx, hy, hz) = (half.x, half.y, half.z);
    let faces: [([Vec3; 4], Vec3); 6] = [
        (
            [
                Vec3::new(cx - hx, cy - hy, cz + hz),
                Vec3::new(cx + hx, cy - hy, cz + hz),
                Vec3::new(cx + hx, cy + hy, cz + hz),
                Vec3::new(cx - hx, cy + hy, cz + hz),
            ],
            Vec3::new(0.0, 0.0, 1.0),
        ),
        (
            [
                Vec3::new(cx + hx, cy - hy, cz - hz),
                Vec3::new(cx - hx, cy - hy, cz - hz),
                Vec3::new(cx - hx, cy + hy, cz - hz),
                Vec3::new(cx + hx, cy + hy, cz - hz),
            ],
            Vec3::new(0.0, 0.0, -1.0),
        ),
        (
            [
                Vec3::new(cx - hx, cy + hy, cz + hz),
                Vec3::new(cx + hx, cy + hy, cz + hz),
                Vec3::new(cx + hx, cy + hy, cz - hz),
                Vec3::new(cx - hx, cy + hy, cz - hz),
            ],
            Vec3::new(0.0, 1.0, 0.0),
        ),
        (
            [
                Vec3::new(cx - hx, cy - hy, cz - hz),
                Vec3::new(cx + hx, cy - hy, cz - hz),
                Vec3::new(cx + hx, cy - hy, cz + hz),
                Vec3::new(cx - hx, cy - hy, cz + hz),
            ],
            Vec3::new(0.0, -1.0, 0.0),
        ),
        (
            [
                Vec3::new(cx + hx, cy - hy, cz + hz),
                Vec3::new(cx + hx, cy - hy, cz - hz),
                Vec3::new(cx + hx, cy + hy, cz - hz),
                Vec3::new(cx + hx, cy + hy, cz + hz),
            ],
            Vec3::new(1.0, 0.0, 0.0),
        ),
        (
            [
                Vec3::new(cx - hx, cy - hy, cz - hz),
                Vec3::new(cx - hx, cy - hy, cz + hz),
                Vec3::new(cx - hx, cy + hy, cz + hz),
                Vec3::new(cx - hx, cy + hy, cz - hz),
            ],
            Vec3::new(-1.0, 0.0, 0.0),
        ),
    ];
    for (quad, normal) in faces {
        let base = (verts.len() / 6) as u16;
        for p in quad {
            push_v(verts, p, normal);
        }
        tris.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        lines.extend_from_slice(&[
            base,
            base + 1,
            base + 1,
            base + 2,
            base + 2,
            base + 3,
            base + 3,
            base,
        ]);
    }
}

fn add_prism(id: MeshId, sides: usize, radius: f32, half_h: f32, spike_scale: f32) -> MeshData {
    let mut verts = Vec::new();
    let mut tris = Vec::new();
    let mut lines = Vec::new();
    for i in 0..sides {
        let a0 = TAU * (i as f32) / (sides as f32);
        let a1 = TAU * ((i + 1) as f32) / (sides as f32);
        let am = 0.5 * (a0 + a1);
        let p0 = Vec3::new(a0.cos() * radius, -half_h, a0.sin() * radius);
        let p1 = Vec3::new(a1.cos() * radius, -half_h, a1.sin() * radius);
        let p2 = Vec3::new(a1.cos() * radius, half_h, a1.sin() * radius);
        let p3 = Vec3::new(a0.cos() * radius, half_h, a0.sin() * radius);
        let n = Vec3::new(am.cos(), 0.0, am.sin());
        let base = (verts.len() / 6) as u16;
        for p in [p0, p1, p2, p3] {
            push_v(&mut verts, p, n);
        }
        tris.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        lines.extend_from_slice(&[base, base + 1, base + 1, base + 2, base + 2, base + 3]);

        let top = Vec3::new(0.0, half_h * spike_scale, 0.0);
        let bot = Vec3::new(0.0, -half_h * spike_scale, 0.0);
        let tb = (verts.len() / 6) as u16;
        let nt = p2.delta(p3).cross(top.delta(p3)).normalize();
        push_v(&mut verts, p3, nt);
        push_v(&mut verts, p2, nt);
        push_v(&mut verts, top, nt);
        tris.extend_from_slice(&[tb, tb + 1, tb + 2]);
        lines.extend_from_slice(&[tb, tb + 2, tb + 1, tb + 2]);

        let bb = (verts.len() / 6) as u16;
        let nb = p0.delta(p1).cross(bot.delta(p1)).normalize();
        push_v(&mut verts, p1, nb);
        push_v(&mut verts, p0, nb);
        push_v(&mut verts, bot, nb);
        tris.extend_from_slice(&[bb, bb + 1, bb + 2]);
        lines.extend_from_slice(&[bb, bb + 2, bb + 1, bb + 2]);
    }
    MeshData {
        id,
        verts,
        tris,
        lines,
    }
}

fn add_torus(
    verts: &mut Vec<f32>,
    tris: &mut Vec<u16>,
    lines: &mut Vec<u16>,
    radii: (f32, f32),
    steps: (usize, usize),
    tilt_x: f32,
) {
    let (major, minor) = radii;
    let (segs, sides) = steps;
    let base = (verts.len() / 6) as u16;
    let (sx, cx) = tilt_x.sin_cos();
    for i in 0..segs {
        let u = TAU * (i as f32) / (segs as f32);
        let (su, cu) = u.sin_cos();
        for j in 0..sides {
            let v = TAU * (j as f32) / (sides as f32);
            let (sv, cv) = v.sin_cos();
            let px = (major + minor * cv) * cu;
            let py = minor * sv;
            let pz = (major + minor * cv) * su;
            let nx = cv * cu;
            let ny = sv;
            let nz = cv * su;
            let ry = py * cx - pz * sx;
            let rz = py * sx + pz * cx;
            let rny = ny * cx - nz * sx;
            let rnz = ny * sx + nz * cx;
            push_v(verts, Vec3::new(px, ry, rz), Vec3::new(nx, rny, rnz));
        }
    }
    for i in 0..segs {
        let ni = (i + 1) % segs;
        for j in 0..sides {
            let nj = (j + 1) % sides;
            let a = base + (i * sides + j) as u16;
            let b = base + (ni * sides + j) as u16;
            let c = base + (ni * sides + nj) as u16;
            let d = base + (i * sides + nj) as u16;
            tris.extend_from_slice(&[a, b, c, a, c, d]);
            if j % 2 == 0 {
                lines.extend_from_slice(&[a, b]);
            }
        }
    }
}

/// Generate all 8 static procedural meshes at startup (`< 5 ms`).
pub fn build_all_meshes() -> Vec<MeshData> {
    let mut av = Vec::new();
    let mut at = Vec::new();
    let mut al = Vec::new();
    add_box(
        &mut av,
        &mut at,
        &mut al,
        Vec3::new(-4.4, 2.2, 0.0),
        Vec3::new(0.45, 2.6, 0.45),
    );
    add_box(
        &mut av,
        &mut at,
        &mut al,
        Vec3::new(4.4, 2.2, 0.0),
        Vec3::new(0.45, 2.6, 0.45),
    );
    add_box(
        &mut av,
        &mut at,
        &mut al,
        Vec3::new(0.0, 4.6, 0.0),
        Vec3::new(4.85, 0.4, 0.5),
    );
    let arch = MeshData {
        id: MeshId::ConduitArch,
        verts: av,
        tris: at,
        lines: al,
    };

    let mut rv = Vec::new();
    let mut rt = Vec::new();
    let mut rl = Vec::new();
    add_box(
        &mut rv,
        &mut rt,
        &mut rl,
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.06, 0.08, 22.0),
    );
    let rail = MeshData {
        id: MeshId::GuideRail,
        verts: rv,
        tris: rt,
        lines: rl,
    };

    let hex = add_prism(MeshId::HexPrism, 6, 0.58, 0.36, 1.15);
    let oct = add_prism(MeshId::SpikedOctahedron, 4, 0.62, 0.2, 3.6);

    let mut tv = Vec::new();
    let mut tt = Vec::new();
    let mut tl = Vec::new();
    add_torus(&mut tv, &mut tt, &mut tl, (0.58, 0.14), (16, 8), 0.0);
    add_torus(&mut tv, &mut tt, &mut tl, (0.44, 0.09), (14, 6), 1.57);
    let torus = MeshData {
        id: MeshId::DoubleTorus,
        verts: tv,
        tris: tt,
        lines: tl,
    };

    let mut sv = Vec::new();
    let mut st = Vec::new();
    let mut sl = Vec::new();
    add_box(
        &mut sv,
        &mut st,
        &mut sl,
        Vec3::new(0.0, 0.7, 0.0),
        Vec3::new(1.05, 0.9, 0.08),
    );
    let shield = MeshData {
        id: MeshId::ShieldWall,
        verts: sv,
        tris: st,
        lines: sl,
    };

    let shard = add_prism(MeshId::Shard, 3, 0.16, 0.14, 2.2);

    let mut fv = Vec::new();
    let mut ft = Vec::new();
    let mut fl = Vec::new();
    add_box(
        &mut fv,
        &mut ft,
        &mut fl,
        Vec3::new(0.0, -0.1, 0.0),
        Vec3::new(4.4, 0.1, 24.0),
    );
    let floor = MeshData {
        id: MeshId::FloorGrid,
        verts: fv,
        tris: ft,
        lines: fl,
    };

    vec![arch, rail, hex, oct, torus, shield, shard, floor]
}
