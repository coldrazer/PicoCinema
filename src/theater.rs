// Geometry in metres. The seated viewer faces -Z at eye level y=0.
include!(concat!(env!("OUT_DIR"), "/glyphs.rs"));
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub color: [f32; 3],
    pub data: [f32; 4],
}
type Point = [f32; 3];
const GOLD: Point = [1., 0.683, 0.327];
const BRASS: Point = [0.62, 0.34, 0.14];
const WOOD: Point = [0.23, 0.118, 0.095];
const INK: Point = [0.045, 0.044, 0.067];
const VELVET: Point = [0.41, 0.078, 0.107];
const STONE: Point = [0.105, 0.093, 0.144];
fn shade(c: Point, f: f32) -> Point {
    c.map(|x| x * f)
}
#[derive(Default)]
pub struct Room(pub Vec<Vertex>);
impl Room {
    fn face(&mut self, v: [Point; 4], c: Point, kind: f32) {
        self.rect_uv(v, c, kind, [0., 0., 1., 1.]);
    }
    fn rect_uv(&mut self, v: [Point; 4], c: Point, kind: f32, [x, y, w, h]: [f32; 4]) {
        for i in [0, 1, 2, 2, 3, 0] {
            let [u, t] = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]][i];
            self.0.push(Vertex {
                pos: v[i],
                color: c,
                data: [u, t, kind, 0.],
            });
        }
    }
    pub fn flat(&mut self, [x, y, z]: Point, w: f32, h: f32, c: Point, kind: f32) {
        let (a, b, l, r) = (y + h * 0.5, y - h * 0.5, x - w * 0.5, x + w * 0.5);
        self.face([[l, a, z], [r, a, z], [r, b, z], [l, b, z]], c, kind);
    }
    fn block(&mut self, center: Point, size: Point, c: Point) {
        let p = |i: usize| {
            std::array::from_fn(|j| {
                center[j] + size[j] * if i & (1 << j) != 0 { 0.5 } else { -0.5 }
            })
        };
        for (corners, k) in [
            ([6, 7, 5, 4], 1.),
            ([3, 2, 0, 1], 0.94),
            ([2, 6, 4, 0], 0.73),
            ([7, 3, 1, 5], 0.73),
            ([2, 3, 7, 6], 1.27),
            ([0, 1, 5, 4], 0.46),
        ] {
            self.face(corners.map(p), shade(c, k), 0.);
        }
    }
    pub fn label(
        &mut self,
        text: &str,
        [cx, cy, z]: Point,
        h: f32,
        tracking: f32,
        c: Point,
        kind: f32,
    ) {
        let glyphs = text.chars().map(glyph);
        let scale = h / 36.;
        let mut x =
            cx - (glyphs.clone().map(|g| g[6] * scale + tracking).sum::<f32>() - tracking) * 0.5;
        for [u, v, w, t, left, base, advance] in glyphs {
            let l = x + left * scale;
            let r = l + w * scale;
            let b = cy - h * 0.5 + base * scale;
            let a = b + t * scale;
            if w > 0. {
                self.rect_uv(
                    [[l, a, z], [r, a, z], [r, b, z], [l, b, z]],
                    c,
                    kind,
                    [u, v, w, t],
                );
            }
            x += advance * scale + tracking;
        }
    }
    // Shared contour from the rear upholstery, over the roll and down the front.
    fn seat(&mut self, x: f32, y: f32, z: f32, number: &str) {
        let contour = |u: f32, t: f32, depth: f32| {
            let a = u * 2. - 1.;
            [
                x + 0.439 * a * (1. - 0.043 * t.powi(4)),
                y + 0.23 + t * (0.848 - 0.112 * a.powi(6)),
                z + 0.135 + 0.115 * t - 0.098 * a * a - 0.048 * a.powi(10) + depth,
            ]
        };
        let profile = [
            (0., 0.),
            (0.68, 0.025),
            (0.91, 0.021),
            (0.956, 0.016),
            (0.985, 0.),
            (1., -0.032),
            (1., -0.112),
            (0.973, -0.145),
            (0.91, -0.165),
            (0.69, -0.177),
            (0.22, -0.162),
            (0., -0.151),
        ];
        for i in 0..16 {
            let u = i as f32 / 16.;
            let v = u + 1. / 16.;
            for (j, pair) in profile.windows(2).enumerate() {
                let [(a, d), (b, e)] = [pair[0], pair[1]];
                let q = [
                    contour(u, a, d),
                    contour(v, a, d),
                    contour(v, b, e),
                    contour(u, b, e),
                ];
                if j < 5 {
                    self.rect_uv(q, VELVET, 4., [u, a, v - u, b - a]);
                } else {
                    self.rect_uv(q, shade(VELVET, 0.79), 4., [u, a, v - u, b - a]);
                }
            }
        }
        for u in [0., 1.] {
            for i in 0..5 {
                let p = |j: usize| contour(u, profile[j].0, profile[j].1);
                self.face(
                    [p(i), p(i + 1), p(10 - i), p(11 - i)],
                    shade(VELVET, 0.54),
                    0.,
                );
            }
        }
        self.flat([x, y + 0.869, z + 0.252], 0.132, 0.054, BRASS, 0.);
        self.flat([x, y + 0.869, z + 0.253], 0.126, 0.048, INK, 0.);
        self.label(number, [x, y + 0.871, z + 0.254], 0.031, 0.004, GOLD, 3.);
        self.block(
            [x, y + 0.39, z - 0.296],
            [0.81, 0.18, 0.61],
            shade(VELVET, 0.68),
        );
        self.block([x, y + 0.19, z - 0.12], [0.67, 0.38, 0.53], INK);
        for sign in [-1., 1.] {
            let ax = x + sign * 0.47;
            self.block(
                [ax, y + 0.35, z - 0.15],
                [0.105, 0.45, 0.69],
                shade(WOOD, 0.47),
            );
            self.block(
                [ax, y + 0.576, z - 0.15],
                [0.109, 0.009, 0.68],
                shade(BRASS, 0.71),
            );
            for k in 0..6 {
                let arc = |j: i32, dz: f32| {
                    let a = (j as f32 / 6. - 0.5) * std::f32::consts::PI;
                    [ax + 0.056 * a.sin(), y + 0.58 + 0.064 * a.cos(), z + dz]
                };
                self.face(
                    [
                        arc(k, -0.5),
                        arc(k + 1, -0.5),
                        arc(k + 1, 0.19),
                        arc(k, 0.19),
                    ],
                    shade(WOOD, 0.59 + (k as f32 * 0.63).sin() * 0.55),
                    0.,
                );
            }
        }
    }
    fn stairs(&mut self, x: f32, y: f32, z: f32) {
        for i in 0..3 {
            let top = y - 0.565 * i as f32 / 3.;
            let back = z + 0.81 - i as f32 * 1.63 / 3.;
            let front = back - 1.63 / 3.;
            let tread = |a: f32, b: f32| [x + a, top, b];
            self.face(
                [
                    tread(-0.56, front),
                    tread(0.56, front),
                    tread(0.56, back),
                    tread(-0.56, back),
                ],
                WOOD,
                14.,
            );
            self.block([x, top - 0.124, back - 0.272], [1.12, 0.24, 0.545], INK);
            for dx in [-0.43, 0.43] {
                self.block(
                    [x + dx, top + 0.002, front + 0.045],
                    [0.18, 0.008, 0.032],
                    GOLD,
                );
            }
        }
    }
}
// The shader cuts these kinds out with discard. Everything else is solid.
fn cutout(v: &Vertex) -> bool {
    matches!(v.data[2] as i32, 3 | 5..=8)
}
pub struct Auditorium {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    // Indices of the solid faces. They come first.
    pub solid: usize,
}
// Solid faces run from the nearest to the seat to the farthest, so the depth
// test rejects most of what they hide before it is shaded. Every face is a quad
// of two triangles, so four shared vertices replace six separate ones.
pub fn auditorium() -> Auditorium {
    let built = build();
    let (mut solid, cut): (Vec<_>, Vec<_>) = built
        .as_chunks::<6>()
        .0
        .iter()
        .partition(|f| !cutout(&f[0]));
    let near = |face: &[Vertex; 6]| {
        face.iter()
            .map(|v| v.pos.iter().map(|x| x * x).sum::<f32>())
            .fold(f32::MAX, f32::min)
    };
    solid.sort_by(|a, b| near(a).total_cmp(&near(b)));
    let count = solid.len() * 6;
    let mut room = Auditorium {
        vertices: Vec::with_capacity(built.len() / 6 * 4),
        indices: Vec::with_capacity(built.len()),
        solid: count,
    };
    for face in solid.into_iter().chain(cut) {
        let base = room.vertices.len() as u32;
        // Room::rect_uv emits corners 0, 1, 2, 2, 3, 0.
        room.vertices.extend([face[0], face[1], face[2], face[4]]);
        room.indices
            .extend([0, 1, 2, 2, 3, 0].map(|corner| base + corner));
    }
    room
}
pub(crate) fn build() -> Vec<Vertex> {
    let mut r = Room::default();
    r.block([0., 0., -10.58], [20., 12., 0.24], INK);
    r.block([0., 0., 7.6], [20., 12., 0.2], STONE);
    r.block([0., 5.83, -1.5], [20., 0.2, 19.], INK);
    for i in 0..7 {
        let z = -9.93 + i as f32 * 2.77;
        r.block([0., 5.36, z], [19.6, 0.35, 0.33], shade(WOOD, 0.48));
        r.block([0., 5.177, z], [19.45, 0.018, 0.3], BRASS);
        r.block([0., 5.159, z], [19.4, 0.028, 0.24], INK);
        for sign in [-1., 1.] {
            r.block([sign * 7.82, 5.39, z + 0.18], [3.48, 0.039, 0.027], GOLD);
        }
    }
    for i in -4..=4 {
        let x = i as f32 * 1.98;
        r.block([x, 5.6, -1.5], [1.87, 0.18, 18.], STONE);
        for n in 0..6 {
            r.block(
                [x + 0.96, 5.55, n as f32 * 3. - 9.],
                [0.026, 0.018, 2.54],
                shade(GOLD, 0.71),
            );
        }
    }
    for s in [-1., 1.] {
        r.block([9.91 * s, 0., -1.], [0.25, 13., 19.], INK);
        for i in 0..9 {
            let z = i as f32 * 2. - 9.35;
            let x = 9.58 * s;
            r.block([x, 0.32, z], [0.25, 10.4, 1.89], WOOD);
            for j in 0..14 {
                r.block(
                    [x - 0.14 * s, 0.32, z - 0.855 + j as f32 * 0.132],
                    [0.092, 10.4, 0.073],
                    STONE,
                );
            }
            r.block([x - 0.2 * s, 1.85, z], [0.14, 2.56, 0.34], INK);
            for k in [-1., 0., 1.] {
                r.block(
                    [x - 0.298 * s, 1.85, z + 0.092 * k],
                    [0.067, 1.76 - 0.46 * k.abs(), 0.052],
                    GOLD,
                );
            }
            for edge in [-1., 1.] {
                r.block(
                    [x - 0.282 * s, 1.85 + edge * 0.95, z],
                    [0.15, 0.062, 0.43],
                    BRASS,
                );
            }
            r.block([x - 0.2 * s, 5.05, z], [0.12, 0.027, 1.89], GOLD);
        }
        // Gather the curtain at the header. The folds widen towards the stage.
        let fold = |u: f32, v: f32| {
            let angle = u * 58. + 0.47 * (u * 19.).sin() + v * (u * 12.).sin();
            [
                s * (6.84 + 2.85 * u),
                5.32 - 9.69 * v,
                -10.206 + (0.065 + 0.072 * v) * angle.sin(),
            ]
        };
        for i in 0..112 {
            let u = i as f32 / 112.;
            let w = 1. / 112.;
            for j in 0..6 {
                let v = j as f32 / 6.;
                let h = 1. / 6.;
                r.rect_uv(
                    [
                        fold(u, v),
                        fold(u + w, v),
                        fold(u + w, v + h),
                        fold(u, v + h),
                    ],
                    VELVET,
                    11.,
                    [u, v, w, h],
                );
            }
        }
        for x in [7.07, 7.19, 8.76, 8.88] {
            r.block([x * s, 0.42, -10.02], [0.048, 8.35, 0.068], BRASS);
            r.flat([x * s, 0.42, -9.975], 0.018, 8.13, GOLD, 0.);
        }
        r.block([8. * s, -2.8, -9.95], [1.25, 2.84, 0.26], INK);
        for k in [-1., 1.] {
            r.flat(
                [s * 8. + k * 0.297, -2.76, -9.795],
                0.567,
                2.64,
                shade(WOOD, 0.53),
                0.,
            );
            r.flat([s * 8. + k * 0.31, -2.75, -9.76], 0.44, 0.042, BRASS, 0.);
            r.flat([s * 8. + k * 0.594, -2.75, -9.75], 0.017, 2.62, BRASS, 0.);
        }
        r.flat([8. * s, -1.14, -9.79], 1.03, 0.31, INK, 0.);
        r.label(
            "EXIT",
            [8. * s, -1.14, -9.73],
            0.18,
            0.048,
            [0.55, 0.94, 0.73],
            3.,
        );
        for i in -2..=2 {
            let h = 1.58 - (i as f32).abs() * 0.43;
            r.flat(
                [s * (8. + 0.163 * i as f32), 1.76, -9.92],
                0.042,
                h,
                GOLD,
                0.,
            );
        }
        for y in [4.74, 4.8] {
            r.flat([s * 4.47, y, -9.88], 4.39, 0.019, BRASS, 0.);
        }
    }
    r.label("PICOCINEMA", [0., 4.76, -9.83], 0.259, 0.174, GOLD, 3.);
    r.flat([0., 0.43, -10.09], 13.68, 7.81, BRASS, 0.);
    r.flat([0., 0.43, -10.08], 13.63, 7.76, INK, 0.);
    r.flat([0., 0.43, -10.], 13.4, 7.5375, [1.; 3], 1.);
    for i in -8..=8 {
        r.flat(
            [i as f32 * 0.78, -3.61, -9.82],
            0.14,
            0.032,
            shade(GOLD, 0.62),
            0.,
        );
    }
    for i in -3..=4 {
        let z = i as f32 * 1.63;
        let y = -1.38 + 0.565 * i as f32;
        for side in [-1., 1.] {
            r.block(
                [side * 3.83, y - 0.33, z],
                [6.55, 0.66, 1.63],
                shade(STONE, 0.51),
            );
            r.block(
                [side * 8.98, y - 0.33, z],
                [1.5, 0.66, 1.63],
                shade(STONE, 0.51),
            );
            r.stairs(side * 7.67, y, z);
            for j in 1..=6 {
                let x = j as f32 * 1.06;
                let number = if side < 0. { 7 - j } else { 6 + j };
                let row = (b'A' + (i + 3) as u8) as char;
                r.seat(x * side, y, z - 0.008 * x * x, &format!("{row}{number:02}"));
            }
        }
        r.stairs(0., y, z);
    }
    r.stairs(0., -3.64, -6.52);
    for i in 0..3 {
        let z = -9.72 + i as f32 * 0.28;
        r.block([0., -3.78 - 0.107 * i as f32, z], [13.8, 0.47, 0.29], WOOD);
        r.flat(
            [0., -3.58 - 0.107 * i as f32, z + 0.149],
            13.69,
            0.016,
            BRASS,
            0.,
        );
    }
    r.block([0., -3.97, -8.], [19., 0.25, 5.], INK);
    r.flat([0., 0.43, -9.94], 4.65, 0.96, [0.036, 0.035, 0.06], 5.);
    r.label("P A U S E D", [0., 0.43, -9.89], 0.31, 0.047, GOLD, 6.);
    r.label("CANNOT PLAY FILE", [0., 0.43, -9.86], 0.25, 0.048, GOLD, 7.);
    r.label(
        "P I C O C I N E M A",
        [0., 0.43, -9.84],
        0.27,
        0.063,
        GOLD,
        8.,
    );
    r.0
}

pub fn glyph(c: char) -> [f32; 7] {
    let c = match c {
        '–' | '—' => '-',
        '‘' | '’' => '\'',
        '“' | '”' => '"',
        '\u{a0}' => ' ',
        ' '..='~' | '¡'..='ÿ' => c,
        _ => '?',
    };
    GLYPHS[c as usize - 32]
}
