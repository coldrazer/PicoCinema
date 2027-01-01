//! One world-space layout for stereo rendering and controller hit testing.
//! Coordinates are in centimeters at the screen, +Y down. Layers project
//! to the same point from the center seat and have separate depth values.
use crate::{
    library::{Captions, Movie},
    theater::{glyph, Room},
};
use glam::{Quat, Vec3};
use std::time::{Duration, Instant};
type Color = [f32; 3];
const PAPER: Color = [1., 0.956, 0.866];
const GOLD: Color = [1., 0.76, 0.48];
const INK: Color = [0.046, 0.042, 0.086];
const TILE: Color = [0.142, 0.132, 0.2];
const DIM: Color = [0.72, 0.72, 0.79];
const ACTIVE: Color = [0.36, 0.205, 0.225];
const PAGE: usize = 5;
const DEPTH: f32 = 8.;

// Keep the dashboard at 1280 × 720 CSS pixels. Android touch events,
// the virtual display and the Vulkan texture all use physical pixels.
pub const WEB_SCALE: i32 = 3;
pub const WEB_WIDTH: i32 = 1280 * WEB_SCALE;
pub const WEB_HEIGHT: i32 = 720 * WEB_SCALE;
pub fn point(p: openxr::Posef, screen: bool) -> Option<[f32; 2]> {
    let depth = if screen { 10. } else { DEPTH };
    let q = p.orientation;
    let ray = Quat::from_xyzw(q.x, q.y, q.z, q.w) * Vec3::NEG_Z;
    if ray.z >= -0.01 {
        return None;
    }
    let o = p.position;
    let intersection = Vec3::new(o.x, o.y, o.z) - ray * ((o.z + depth) / ray.z);
    Some([
        intersection.x * 1000. / depth,
        -intersection.y * 1000. / depth,
    ])
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Web,
    Navigate(&'static str),
    Type(char),
    Tap(i32, i32),
    Toggle,
    Browser,
    Choose(usize),
    Page(i32),
    Move(i32),
    Confirm,
    Seek(i64),
    Jump(i64),
    Volume(i32),
    Mute,
    Subtitles,
    Hide,
    Show,
}
#[derive(Clone, Copy)]
struct Rect(f32, f32, f32, f32);
impl Rect {
    fn has(&self, [x, y]: [f32; 2]) -> bool {
        (x - self.0).abs() <= self.2 * 0.5 && (y - self.1).abs() <= self.3 * 0.5
    }
}
fn pos(x: f32, y: f32, layer: i32) -> [f32; 3] {
    let d = DEPTH - layer as f32 * 0.012;
    [x * d / 1000., -y * d / 1000., -d]
}
fn stamp(us: i64) -> String {
    let t = us.max(0) / 1_000_000;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{:02}:{:02}", t / 60, t % 60)
    }
}
pub struct Panel {
    pub current: usize,
    pub paused: bool,
    pub volume: u8,
    pub browsing: bool,
    pub cc: bool,
    restored: u8,
    cursor: usize,
    visible_until: Instant,
    hits: Vec<(Rect, Action)>,
    pub mesh: Room,
    rays: [Option<[f32; 2]>; 2],
    pub now: i64,
    pub duration: i64,
    pub failed: bool,
    pub silent: bool,
}
impl Panel {
    pub fn new(current: usize) -> Self {
        Self {
            current,
            paused: false,
            volume: 100,
            restored: 100,
            cc: true,
            cursor: current,
            visible_until: Instant::now() + Duration::from_secs(5),
            browsing: false,
            hits: Vec::with_capacity(16),
            mesh: Room(Vec::with_capacity(4096)),
            rays: [None; 2],
            now: 0,
            duration: 0,
            failed: false,
            silent: false,
        }
    }
    pub fn visible(&self) -> bool {
        self.paused || self.browsing || self.failed || Instant::now() < self.visible_until
    }
    pub fn playing(&self) -> bool {
        !self.paused && !self.browsing
    }
    pub fn click(&self, hit: Option<[f32; 2]>) -> Action {
        if let Some(pt) = hit.filter(|_| self.visible()) {
            for (area, action) in &self.hits {
                if area.has(pt) {
                    if matches!(action, Action::Seek(_)) {
                        let f = ((pt[0] + 476.) / 952.).clamp(0., 1.);
                        return Action::Seek((f as f64 * self.duration as f64) as i64);
                    }
                    return *action;
                }
            }
            if self.browsing || pt[1] > 154. {
                return Action::Show;
            }
        }
        if self.browsing {
            Action::Show
        } else {
            Action::Toggle
        }
    }
    pub fn act(&mut self, action: Action, count: usize) -> Option<i64> {
        use Action::*;
        self.visible_until = Instant::now() + Duration::from_secs(5);
        let mut target = None;
        match action {
            Toggle => {
                self.browsing = false;
                self.paused = !self.paused;
            }
            Hide => {
                self.browsing = false;
                self.visible_until = Instant::now();
            }
            Show | Web | Navigate(_) | Type(_) | Tap(..) => {}
            Browser => {
                self.browsing = !self.browsing;
                self.cursor = self.current;
            }
            Page(d) => {
                self.cursor = ((self.cursor / PAGE)
                    .saturating_add_signed(d as isize)
                    .min((count - 1) / PAGE))
                    * PAGE
            }
            Move(d) => self.cursor = self.cursor.saturating_add_signed(d as isize).min(count - 1),
            Confirm if self.browsing => return self.act(Choose(self.cursor), count),
            Confirm => return self.act(Toggle, count),
            Choose(i) if i < count => {
                self.browsing = false;
                self.current = i;
                self.paused = false;
                self.duration = 0;
                self.failed = false;
                target = Some(0);
            }
            Choose(_) => {}
            Jump(delta) => {
                return self.act(Seek(self.now.saturating_add(delta * 1_000_000)), count)
            }
            Seek(t) if self.duration > 0 && !self.failed => {
                // Leave room for one last decodable frame, including low-rate files.
                target = Some(t.clamp(0, (self.duration - 150_000).max(0)));
            }
            Seek(_) => {}
            Volume(step) => self.volume = (self.volume as i32 + step).clamp(0, 100) as u8,
            Mute => {
                if self.volume == 0 {
                    self.volume = self.restored
                } else {
                    self.restored = self.volume;
                    self.volume = 0;
                }
            }
            Subtitles => self.cc = !self.cc,
        }
        if let Some(t) = target {
            self.now = t;
        }
        log::info!(
            "UI {action:?} movie={} paused={} browser={} volume={} cc={} target={target:?}",
            self.current,
            self.paused,
            self.browsing,
            self.volume,
            self.cc
        );
        target
    }
    fn rect(&mut self, Rect(x, y, w, h): Rect, color: Color, z: i32) {
        let p = pos(x, y, z);
        self.mesh
            .flat(p, w * (-p[2]) / 1000., h * (-p[2]) / 1000., color, 9.);
    }
    fn text(&mut self, text: &str, area: Rect, size: f32, color: Color, z: i32) {
        let p = pos(area.0, area.1, z);
        let w = text.chars().map(|c| glyph(c)[6]).sum::<f32>();
        let h = size.min(36. * area.2 / w.max(1.));
        self.mesh.label(text, p, h * (-p[2]) / 1000., 0., color, 3.);
    }
    fn button(&mut self, r: Rect, label: &str, a: Action, on: bool) {
        let hover = self.rays.iter().flatten().any(|p| r.has(*p));
        let (bg, fg) = if hover {
            (PAPER, INK)
        } else if on {
            (GOLD, INK)
        } else {
            (TILE, PAPER)
        };
        self.hits.push((r, a));
        self.rect(r, bg, 1);
        self.text(label, Rect(r.0, r.1 - 2., r.2 - 22., r.3), 21., fg, 2);
    }
    pub fn paint(&mut self, movies: &[Movie], track: &Captions, rays: [Option<[f32; 2]>; 2]) {
        self.rays = rays;
        self.hits.clear();
        self.mesh.0.clear();
        if self.browsing {
            self.library(movies);
        } else {
            if self.visible() {
                self.transport(&movies[self.current], track.len() > 0)
            }
            if self.cc && !self.failed {
                let lines = track.at(self.now);
                let end = if self.visible() { 122. } else { 282. };
                for (i, line) in lines.iter().rev().enumerate() {
                    let y = end - i as f32 * 48.;
                    let width =
                        (line.chars().map(|c| glyph(c)[6]).sum::<f32>() * 29. / 36.).min(1170.);
                    self.rect(Rect(0., y, width + 38., 48.), INK, 3);
                    self.text(line, Rect(0., y - 3., 1170., 48.), 29., PAPER, 4);
                }
            }
        }
        if self.visible() {
            for [x, y] in rays.into_iter().flatten() {
                if x.abs() < 680. && (-425.0..400.0).contains(&y) {
                    self.rect(Rect(x, y, 21., 21.), INK, 5);
                    self.rect(Rect(x, y, 14., 14.), GOLD, 6);
                }
            }
        }
    }
    pub fn web_click(&self, hit: Option<[f32; 2]>) -> Option<Action> {
        let pt = hit?;
        if let Some((_, action)) = self.hits.iter().find(|(area, _)| area.has(pt)) {
            return Some(*action);
        }
        // The cinema screen is 13.4 x 7.5375 m, centered 43 cm above eye level.
        let u = pt[0] / 1340. + 0.5;
        let v = (pt[1] + 43.) / 753.75 + 0.5;
        if (0.0..1.).contains(&u) && (0.0..1.).contains(&v) {
            Some(Action::Tap(
                (u * WEB_WIDTH as f32) as i32,
                (v * WEB_HEIGHT as f32) as i32,
            ))
        } else {
            None
        }
    }
    pub fn web_paint(
        &mut self,
        rays: [Option<[f32; 2]>; 2],
        keys: bool,
        shift: bool,
        message: Option<&str>,
    ) {
        use Action::*;
        self.rays = rays;
        self.hits.clear();
        self.mesh.0.clear();
        if let Some(text) = message {
            self.text(text, Rect(0., -43., 1100., 72.), 34., PAPER, 1);
        }
        self.rect(Rect(0., 381., 1340., 82.), INK, 0);
        for (i, (name, command)) in [
            ("Home", "home"),
            ("Back", "back"),
            ("Forward", "forward"),
            ("Reload", "reload"),
            ("Up", "up"),
            ("Down", "down"),
            ("Keyboard", "keys"),
            ("Browser", "external"),
            ("Local", "local"),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(
                Rect((i as f32 - 4.) * 147., 381., 139., 61.),
                name,
                if command == "local" {
                    Web
                } else {
                    Navigate(command)
                },
                command == "local" || command == "keys" && keys,
            );
        }
        if keys {
            self.rect(Rect(0., 150., 1010., 356.), INK, 0);
            // Absorb taps in the gaps so they cannot activate the page underneath.
            let rows = if shift {
                ["!=#$%^&*()", "QWERTYUIOP", "ASDFGHJKL:", "ZXCVBNM_?+"]
            } else {
                ["1234567890", "qwertyuiop", "asdfghjkl/", "zxcvbnm.-@"]
            };
            for (i, row) in rows.iter().enumerate() {
                for (j, c) in row.chars().enumerate() {
                    self.button(
                        Rect((j as f32 - 4.5) * 98., 16. + 67. * i as f32, 90., 59.),
                        &c.to_string(),
                        Type(c),
                        false,
                    );
                }
            }
            for (i, (name, cmd)) in [
                ("Shift", "shift"),
                ("Space", "space"),
                ("Delete", "delete"),
                ("Enter", "enter"),
                ("Done", "keys"),
            ]
            .into_iter()
            .enumerate()
            {
                self.button(
                    Rect((i as f32 - 2.) * 196., 284., 188., 59.),
                    name,
                    Navigate(cmd),
                    cmd == "shift" && shift || cmd == "keys",
                );
            }
            self.hits.push((Rect(0., 150., 1010., 356.), Show));
        }
        for [x, y] in rays.into_iter().flatten() {
            if x.abs() < 680. && y.abs() < 430. {
                self.rect(Rect(x, y, 15., 15.), INK, 5);
                self.rect(Rect(x, y, 9., 9.), GOLD, 6);
            }
        }
    }
    fn transport(&mut self, movie: &Movie, has_track: bool) {
        use Action::*;
        self.rect(Rect(0., 268., 1280., 216.), INK, 0);
        let label = short(&movie.name);
        self.text(&label, Rect(0., 195., 760., 38.), 24., PAPER, 1);
        self.text(
            if self.failed {
                "FILE ERROR"
            } else if self.paused {
                "PAUSED"
            } else {
                "PLAYING"
            },
            Rect(-532., 196., 162., 34.),
            16.,
            GOLD,
            1,
        );
        self.button(Rect(520., 193., 205., 46.), "Web Theater", Web, true);
        self.text(
            &stamp(self.now),
            Rect(-554., 244., 129., 40.),
            20.,
            PAPER,
            1,
        );
        self.text(
            &stamp(self.duration),
            Rect(554., 244., 129., 40.),
            20.,
            DIM,
            1,
        );
        let fraction = (self.now as f32 / self.duration.max(1) as f32).clamp(0., 1.);
        let w = fraction * 952.;
        let bar = Rect(0., 246., 980., 56.);
        self.hits.push((bar, Seek(0)));
        self.rect(Rect(0., 246., 952., 8.), TILE, 1);
        if w > 0. {
            self.rect(Rect(-476. + w / 2., 246., w, 8.), GOLD, 2)
        }
        self.rect(Rect(-476. + w, 246., 21., 21.), PAPER, 3);
        for [x, y] in self.rays.into_iter().flatten() {
            if bar.has([x, y]) {
                let t = ((x + 476.) / 952.).clamp(0., 1.) * self.duration as f32;
                let r = Rect(x, 194., 154., 42.);
                self.rect(r, ACTIVE, 3);
                self.text(&stamp(t as i64), r, 19., PAPER, 4);
            }
        }
        let (paused, cc, volume, silent) = (self.paused, self.cc, self.volume, self.silent);
        let mut key = |x, w, label: &str, a, on| self.button(Rect(x, 314., w, 72.), label, a, on);
        key(-539., 158., "Movies", Browser, false);
        key(-376., 138., "-10 s", Jump(-10), false);
        key(
            -198.,
            186.,
            if paused { "Play" } else { "Pause" },
            Toggle,
            true,
        );
        key(-21., 138., "+10 s", Jump(10), false);
        key(
            148.,
            170.,
            if !has_track {
                "No CC"
            } else if cc {
                "CC on"
            } else {
                "CC off"
            },
            if has_track { Subtitles } else { Show },
            false,
        );
        key(289., 78., "-", Volume(-10), false);
        key(
            433.,
            180.,
            &if silent {
                "No sound".to_string()
            } else if volume == 0 {
                "Muted".to_string()
            } else {
                format!("Vol  {}%", volume)
            },
            Mute,
            false,
        );
        key(579., 78., "+", Volume(10), false);
    }
    fn library(&mut self, movies: &[Movie]) {
        use Action::*;
        let page = self.cursor / PAGE;
        self.rect(Rect(0., -42., 1100., 688.), INK, 0);
        self.text(
            "Movie library",
            Rect(-304., -324., 406., 64.),
            39.,
            PAPER,
            1,
        );
        self.button(Rect(409., -321., 196., 64.), "Close", Browser, false);
        for (i, m) in movies.iter().enumerate().skip(page * PAGE).take(PAGE) {
            let y = -219. + (i % PAGE) as f32 * 89.;
            let r = Rect(0., y, 1016., 78.);
            self.hits.push((r, Choose(i)));
            let hot = self.rays.iter().flatten().any(|p| r.has(*p));
            self.rect(r, if hot { ACTIVE } else { TILE }, 1);
            if self.cursor == i {
                self.rect(Rect(-498., y, 7., 52.), GOLD, 2);
            }
            let title = short(&m.name);
            self.text(
                &title,
                Rect(-105., y - 2., 720., 70.),
                25.,
                if i == self.current { GOLD } else { PAPER },
                2,
            );
            let flag = if m.file.is_none() {
                "DEMO   CC"
            } else if m.track.is_some() {
                "MP4   CC"
            } else {
                "MP4"
            };
            self.text(flag, Rect(390., y - 1., 185., 55.), 17., DIM, 2);
        }
        if movies.len() == 1 {
            self.text(
                "Add MP4 files to the Movies folder",
                Rect(0., -33., 940., 55.),
                25.,
                DIM,
                2,
            );
            self.text(
                "Relaunch PicoCinema to refresh",
                Rect(0., 22., 940., 55.),
                21.,
                DIM,
                2,
            );
        }
        if page > 0 {
            self.button(Rect(-403., 235., 210., 66.), "Previous", Page(-1), false)
        }
        if (page + 1) * PAGE < movies.len() {
            self.button(Rect(403., 235., 210., 66.), "Next", Page(1), false)
        }
        self.text(
            &format!(
                "Page {} / {}   ·   {} {}",
                page + 1,
                movies.len().div_ceil(PAGE),
                movies.len(),
                if movies.len() == 1 { "title" } else { "titles" }
            ),
            Rect(0., 232., 510., 60.),
            20.,
            GOLD,
            1,
        );
    }
}

fn short(s: &str) -> String {
    if s.chars().count() <= 38 {
        s.into()
    } else {
        format!(
            "{}...{}",
            s.chars().take(24).collect::<String>(),
            s.chars().skip(s.chars().count() - 10).collect::<String>()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    fn demo() -> Movie {
        Movie {
            name: "One".into(),
            file: None,
            track: None,
        }
    }
    #[test]
    fn hit_testing_and_navigation() {
        let mut p = Panel::new(0);
        let mut films = vec![demo()];
        for _ in 0..5 {
            films.push(demo());
        }
        let track = Captions::load(&films[0]);
        p.duration = 24_000_000;
        let rays = [point(openxr::Posef::IDENTITY, false), None];
        assert_eq!(rays[0], Some([0., 0.]));
        p.paint(&films, &track, rays);
        assert_eq!(p.click(Some([0., 246.])), Seek(12_000_000));
        assert_eq!(p.click(Some([-539., 314.])), Browser);
        p.act(Browser, 6);
        assert!(!p.playing());
        p.paint(&films, &track, rays);
        assert!(p.mesh.0.len() < 4096);
        assert_eq!(p.click(Some([400., 235.])), Page(1));
        p.act(Page(1), 6);
        p.paint(&films, &track, rays);
        assert_eq!(p.click(Some([0., -219.])), Choose(5));
        assert_eq!(p.act(Confirm, 6), Some(0));
        assert_eq!(p.current, 5);
        assert!(p.playing());
        p.act(Hide, 6);
        assert!(!p.visible());
    }
    #[test]
    fn web_targets() {
        let mut p = Panel::new(0);
        p.paint(&[demo()], &Captions::default(), [None; 2]);
        assert_eq!(p.click(Some([520., 193.])), Web);
        p.web_paint([None; 2], false, false, None);
        assert_eq!(p.web_click(Some([0., -43.])), Some(Tap(1920, 1080)));
        assert_eq!(p.web_click(Some([-670., -419.875])), Some(Tap(0, 0)));
        assert_eq!(p.web_click(Some([669.9, 333.8])), Some(Tap(3839, 2159)));
        assert_eq!(p.web_click(Some([0., 333.875])), None);
        assert_eq!(p.web_click(Some([670., -43.])), None);
        assert_eq!(p.web_click(Some([-588., 381.])), Some(Navigate("home")));
        assert_eq!(p.web_click(Some([588., 381.])), Some(Web));
        p.web_paint([None; 2], true, true, None);
        assert_eq!(p.web_click(Some([-441., 83.])), Some(Type('Q')));
        assert_eq!(p.web_click(Some([0., 83.])), Some(Show));
        assert!(p.mesh.0.len() < 4096);
    }
    #[test]
    fn transport_state() {
        let mut p = Panel::new(0);
        p.duration = 24_000_000;
        p.act(Toggle, 1);
        assert_eq!(p.act(Jump(-10), 1), Some(0));
        assert_eq!(p.act(Jump(10), 1), Some(10_000_000));
        assert_eq!(p.act(Seek(i64::MAX), 1), Some(23_850_000));
        assert!(p.paused);
        p.act(Volume(-30), 1);
        p.act(Mute, 1);
        assert_eq!(p.volume, 0);
        p.act(Mute, 1);
        assert_eq!(p.volume, 70);
        p.act(Subtitles, 1);
        assert!(!p.cc);
        p.act(Move(1), 1);
        p.act(Show, 1);
    }
}
