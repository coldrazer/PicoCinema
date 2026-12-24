// Offline short film for the decoder test. Run tools/render.sh with your own sound bed.
use std::{
    f32::consts::TAU,
    io::{self, Write},
};
fn hash(x: i32, y: i32) -> f32 {
    let mut x = (x as u32).wrapping_mul(192391) ^ (y as u32).wrapping_mul(92717);
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    (x ^ (x >> 16)) as f32 / u32::MAX as f32
}
fn noise(x: f32, y: f32) -> f32 {
    let (a, b) = (x.floor() as i32, y.floor() as i32);
    let s = |v: f32| v * v * (3. - 2. * v);
    let (x, y) = (s(x - a as f32), s(y - b as f32));
    (hash(a, b) * (1. - x) + x * hash(a + 1, b)) * (1. - y)
        + y * (hash(a, b + 1) * (1. - x) + x * hash(a + 1, b + 1))
}
fn fbm(mut x: f32, mut y: f32) -> f32 {
    let (mut k, mut f) = (0.5, 0.);
    for _ in 0..7 {
        f += noise(x, y) * k;
        (x, y) = (x * 1.73 + y * 1.01, y * 1.73 - x * 1.01);
        k *= 0.52;
    }
    f
}
fn sky(x: f32, y: f32) -> [f32; 3] {
    let a = fbm(x * 3., y * 3.);
    let dust = fbm(x * 6. + a * 1.8, y * 5. - a * 0.7);
    let cloud = ((0.58 - (y - x * 0.4 + 0.21 + a * 0.66).abs()) * 1.5).max(0.) * dust * dust;
    let s = hash((x * 720.) as i32, (y * 720.) as i32);
    let star = if s > 0.997 { (s - 0.997) * 72000. } else { 0. };
    let sun = ((x + 1.08).powi(2) + (y + 0.34).powi(2) + 0.0005)
        .recip()
        .powf(0.62);
    [
        6. + star + cloud * 180. + sun * 10.,
        10. + star + cloud * 114. + sun * 7.,
        25. + star + cloud * 195. + sun * 4.,
    ]
}
fn main() {
    let background: Vec<_> = (0..900 * 1500)
        .map(|i| {
            sky(
                (i % 1500) as f32 / 360. - 2.08,
                (i / 1500) as f32 / 360. - 1.25,
            )
        })
        .collect();
    let mut out = io::BufWriter::new(io::stdout().lock());
    for start in (0..576).step_by(16) {
        std::thread::scope(|scope| {
            let bg = &background;
            let handles: Vec<_> = (start..start + 16)
                .map(|frame| {
                    scope.spawn(move || {
                        let mut data = vec![0u8; 1280 * 720 * 3];
                        let (t, u) = (frame as f32 / 576. * TAU).sin_cos();
                        for (i, p) in data.chunks_exact_mut(3).enumerate() {
                            let x = i % 1280;
                            let y = i / 1280;
                            let mut rgb = bg[(y + (90. + 21. * t) as usize) * 1500
                                + (x + (108. + 45. * u) as usize)];
                            let x = (x as f32 - 640.) / 360.;
                            let y = (y as f32 - 360.) / 360.;
                            let scale = 0.7 + 0.08 * u;
                            let (a, b) = ((x - 0.3 - 0.33 * u) / scale, (y + 0.08 * t) / scale);
                            let (a, b) = (a * 0.956 - b * 0.293, b * 0.956 + a * 0.293);
                            let r = a * a + b * b;
                            let ring = (a * a + (b * 4.4).powi(2)).sqrt();
                            let draw_ring = ring > 1.22 && ring < 2.31 && (r > 1. || b > 0.);
                            if r < 1. {
                                let z = (1. - r).sqrt();
                                let light = (-0.72 * a - 0.63 * b + 0.29 * z).max(0.).sqrt();
                                let long = a.atan2(z) + t * 0.4;
                                let lat = b + 0.05 * z;
                                let band =
                                    fbm(long * 2., 14. * lat + noise(long * 5., lat * 13.) * 0.68);
                                let v = fbm(long * 7., lat * 70. + band * 3.);
                                let edge = r.powi(12);
                                let k = light
                                    * (0.43 + band * 0.8 + v * 0.34)
                                    * (if b > 0.06 && b < 0.17 && a > 0.0 {
                                        0.72
                                    } else {
                                        1.
                                    });
                                rgb = [
                                    9. + (248. - v * 44.) * k + 65. * edge,
                                    17. + (126. + v * 87.) * k + 91. * edge,
                                    38. + (41. + v * 116.) * k + 97. * edge,
                                ];
                            } else {
                                let glow = 0.002 / (r - 1. + 0.006);
                                for (j, c) in rgb.iter_mut().enumerate() {
                                    *c += glow * [140., 220., 255.][j];
                                }
                            }
                            if draw_ring {
                                let bands = noise(ring * 38., 7.) * 0.34
                                    + noise(ring * 194., 4.) * 0.38
                                    + 0.27;
                                let v = bands
                                    * if ring > 1.79 && ring < 1.87 {
                                        0.07
                                    } else if ring > 2.2 {
                                        0.34
                                    } else {
                                        1.
                                    };
                                let k = if a > 0.4 && b > 0.1 { 0.46 } else { 1. };
                                for (j, c) in rgb.iter_mut().enumerate() {
                                    *c = *c * (1. - v) + v * [255., 218., 172.][j] * k;
                                }
                            }
                            let (mx, my) =
                                ((x + 1.01 + 0.34 * t) / 0.163, (y - 0.39 * u - 0.17) / 0.163);
                            let rr = mx * mx + my * my;
                            if rr < 1. {
                                let z = (1. - rr).sqrt();
                                let l = (-0.76 * mx - 0.53 * my - 0.19 * z).max(0.).sqrt()
                                    * (0.56 + fbm(mx * 6., my * 7.));
                                rgb = [8. + 122. * l, 14. + 171. * l, 25. + 191. * l];
                            }
                            for j in 0..3 {
                                p[j] = (rgb[j] + (hash(i as i32, 8) - 0.5) * 2.) as u8;
                            }
                        }
                        data
                    })
                })
                .collect();
            for h in handles {
                out.write_all(&h.join().unwrap()).unwrap();
            }
        });
    }
}
