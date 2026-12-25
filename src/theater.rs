// Geometry in metres. The seated viewer faces -Z at eye level y=0.
include!(concat!(env!("OUT_DIR"), "/glyphs.rs"));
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
    fn seat(&mut self, x: f32, y: f32, z: f32) {
        // Curved padded back, piping, headrest, cushion and two arms.
        let point = |i: usize, j: usize| {
            let t = i as f32 / 12. * 2. - 1.;
            let f = j as f32 / 5.;
            [
                x + 0.425 * t,
                y + 0.21 + f * (0.81 - 0.1 * t.powi(6)),
                z + 0.15 + 0.09 * f - 0.10 * t * t + 0.027 * (f * std::f32::consts::PI).sin(),
            ]
        };
        for i in 0..12 {
            for j in 0..5 {
                let quad = [
                    point(i, j + 1),
                    point(i + 1, j + 1),
                    point(i + 1, j),
                    point(i, j),
                ];
                let k = 0.47 + 0.34 * (i as f32 * 0.283).sin() + j as f32 * 0.048;
                let seam = if j == 4 { 0.8 } else { 1. };
                self.face(quad, shade(VELVET, k * seam), 4.);
            }
            let a = point(i, 5);
            let b = point(i + 1, 5);
            let rim = |[x, y, z]: Point| [x, y - 0.018, z + 0.012];
            self.face([a, b, rim(b), rim(a)], shade(VELVET, 1.55), 0.);
        }
        self.block(
            [x, y + 0.75, z + 0.083],
            [0.78, 0.40, 0.12],
            shade(VELVET, 0.78),
        );
        self.block([x, y + 0.39, z - 0.16], [0.81, 0.19, 0.62], VELVET);
        self.block([x, y + 0.2, z - 0.12], [0.67, 0.38, 0.53], INK);
        for s in [-1., 1.] {
            self.block(
                [x + s * 0.468, y + 0.43, z - 0.095],
                [0.109, 0.33, 0.66],
                shade(WOOD, 0.58),
            );
            self.block(
                [x + s * 0.468, y + 0.611, z - 0.095],
                [0.121, 0.049, 0.68],
                shade(VELVET, 0.8),
            );
        }
    }
}
pub fn auditorium() -> Vec<Vertex> {
    let mut r = Room::default();
    r.block([0., 0., -10.58], [20., 12., 0.24], INK);
    r.block([0., 0., 7.6], [20., 12., 0.2], STONE);
    r.block([0., 5.83, -1.5], [20., 0.2, 19.], INK);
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
            r.block([x - 0.29 * s, 1.85, z], [0.065, 2.18, 0.072], GOLD);
            r.block([x - 0.2 * s, 5.05, z], [0.12, 0.027, 1.89], GOLD);
        }
        for i in 0..18 {
            let x = s * (6.93 + i as f32 * 0.145);
            r.block(
                [x, 0., -10.23],
                [0.146, 10.6, 0.12 + 0.08 * (i as f32 * 1.9).sin()],
                shade(VELVET, 0.82 + 0.23 * (i as f32 * 2.1).sin()),
            );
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
        r.block([0., y - 0.33, z], [19., 0.66, 1.63], shade(STONE, 0.7));
        for j in -6..=6 {
            if i == 0 && j == 0 {
                continue;
            }
            let x = j as f32 * 1.06;
            r.seat(x, y, z);
        }
        for s in [-1., 1.] {
            for step in 0..3 {
                r.block(
                    [
                        7.68 * s,
                        y - 0.188 * step as f32,
                        z - 0.30 - step as f32 * 0.54,
                    ],
                    [1.23, 0.24, 0.55],
                    STONE,
                );
                r.block(
                    [
                        7.68 * s,
                        y + 0.125 - 0.188 * step as f32,
                        z - 0.54 - step as f32 * 0.54,
                    ],
                    [1.07, 0.014, 0.035],
                    GOLD,
                );
            }
        }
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
