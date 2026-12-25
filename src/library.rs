//! App-owned storage only. The bundled movie always remains selectable.
use std::{io::Read, path::PathBuf};

#[derive(Debug)]
pub struct Movie {
    pub name: String,
    pub file: Option<PathBuf>,
    pub track: Option<PathBuf>,
}

pub fn scan(roots: impl Iterator<Item = PathBuf>) -> (Vec<Movie>, usize) {
    let mut movies = vec![Movie {
        name: "Orbit".into(),
        file: None,
        track: None,
    }];
    let mut initial = 0;
    for root in roots {
        let legacy = root.join("movie.mp4");
        if legacy.is_file() && initial == 0 {
            initial = movies.len();
            movies.push(local(legacy));
        }
        let mut files: Vec<_> = std::fs::read_dir(root.join("Movies"))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mp4")))
            .collect();
        files.sort_by_cached_key(|p| p.to_string_lossy().to_lowercase());
        movies.extend(files.into_iter().map(local));
    }
    (movies, initial)
}

fn local(path: PathBuf) -> Movie {
    let track = ["srt", "vtt", "SRT", "VTT"]
        .into_iter()
        .map(|ext| path.with_extension(ext))
        .find(|p| p.is_file());
    let name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    Movie {
        name,
        file: Some(path),
        track,
    }
}

#[derive(Debug)]
struct Cue {
    start: i64,
    end: i64,
    lines: Vec<String>,
}

#[derive(Default)]
pub struct Captions(Vec<Cue>);

fn timestamp(s: &str) -> Option<i64> {
    let (clock, frac) = s.split_once([',', '.'])?;
    if frac.len() != 3 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut parts = clock.rsplit(':');
    let sec: u32 = parts.next()?.parse().ok()?;
    let min: u32 = parts.next()?.parse().ok()?;
    let h: u32 = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() || sec >= 60 || min >= 60 || h > 999 {
        return None;
    }
    Some(((h * 3600 + min * 60 + sec) as i64 * 1000 + frac.parse::<i64>().ok()?) * 1000)
}

fn wrap(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut clean = String::new();
        let mut tag = false;
        for c in line.chars() {
            match c {
                '<' => tag = true,
                '>' if tag => tag = false,
                _ if !tag => clean.push(c),
                _ => {}
            }
        }
        let mut cur = String::new();
        for word in clean.split_whitespace() {
            if !cur.is_empty() && cur.chars().count() + word.chars().count() >= 46 {
                out.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ')
            }
            for ch in word.chars() {
                if cur.chars().count() == 46 {
                    out.push(std::mem::take(&mut cur));
                }
                cur.push(ch);
            }
        }
        if !cur.is_empty() {
            out.push(cur)
        }
    }
    out.truncate(3);
    out
}

impl Captions {
    pub fn load(movie: &Movie) -> Self {
        if movie.file.is_none() {
            return Self::parse(include_str!("../assets/orbit.vtt"));
        }
        let mut text = String::new();
        if let Some(p) = &movie.track {
            const LIMIT: u64 = 2 * 1024 * 1024;
            if std::fs::File::open(p)
                .and_then(|f| f.take(LIMIT + 1).read_to_string(&mut text))
                .is_ok_and(|n| n <= LIMIT as usize)
            {
                return Self::parse(&text);
            }
        }
        Self::default()
    }
    fn parse(input: &str) -> Self {
        let mut cues = Vec::new();
        let input = input
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let mut lines = input.lines().map(str::trim).peekable();
        while let Some(line) = lines.next() {
            let Some((left, right)) = line.split_once("-->") else {
                continue;
            };
            let (Some(start), Some(end)) = (
                timestamp(left.trim()),
                right.split_whitespace().next().and_then(timestamp),
            ) else {
                continue;
            };
            let mut body = String::new();
            while let Some(&s) = lines.peek() {
                if s.is_empty() || s.contains("-->") {
                    break;
                }
                lines.next();
                if body.len() < 4096 {
                    body.extend(s.chars().take(256));
                    body.push('\n');
                }
            }
            let lines = wrap(&body);
            if end > start && !lines.is_empty() {
                cues.push(Cue { start, end, lines })
            }
        }
        cues.sort_by_key(|c| c.start);
        Self(cues)
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn at(&self, time: i64) -> &[String] {
        let idx = self.0.partition_point(|c| c.start <= time);
        if idx > 0 && time < self.0[idx - 1].end {
            &self.0[idx - 1].lines
        } else {
            &[]
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn subtitle_boundaries_and_seek() {
        let c=Captions::parse("\u{feff}1\r\n00:00:01,200 --> 00:00:02,000\r\n<i>Café</i>\r\nWorld\r\n\r\n00:02.000 --> 00:03.001 align:start\nnext\n\ninvalid --> 00:09.000\nfail");
        assert_eq!(c.len(), 2);
        assert!(c.at(1_199_999).is_empty());
        assert_eq!(c.at(2_000_000), ["next"]);
        assert!(c.at(3_001_000).is_empty());
        assert_eq!(c.at(1_200_000), ["Café", "World"]);
        assert_eq!(wrap(&"a".repeat(95)).len(), 3);
    }
    #[test]
    fn library_filters_and_matches() {
        let d = std::env::temp_dir().join(format!("cinema-test-{}", std::process::id()));
        let root = d.join("Movies");
        std::fs::create_dir_all(&root).unwrap();
        for f in ["Z.mp4", "clip.txt", "a.MP4", "a.srt"] {
            std::fs::write(root.join(f), "").unwrap()
        }
        std::fs::write(d.join("movie.mp4"), "").unwrap();
        let (m, i) = scan(std::iter::once(d.clone()));
        assert_eq!(i, 1);
        assert_eq!(m.len(), 4);
        assert!(m[2].track.is_some());
        assert_eq!(m[2].name, "a");
        assert_eq!(Captions::load(&m[0]).len(), 5);
        std::fs::remove_dir_all(d).unwrap()
    }
}
