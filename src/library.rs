//! App-owned storage only. The bundled movie always remains selectable.
use std::{
    io::Read,
    path::{Path, PathBuf},
};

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
        .find(|p| p.is_file())
        .or_else(|| tagged(&path));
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

// Accept a language tag, as in Example.en.srt or Example.pt-BR.vtt.
fn tagged(movie: &Path) -> Option<PathBuf> {
    let stem = movie.file_stem()?.to_str()?;
    let mut found: Vec<_> = std::fs::read_dir(movie.parent()?)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or_default();
            let tag = p
                .file_stem()
                .and_then(|x| x.to_str())
                .and_then(|x| x.strip_prefix(stem)?.strip_prefix('.'));
            ["srt", "vtt"].iter().any(|x| ext.eq_ignore_ascii_case(x))
                && tag.is_some_and(|t| {
                    let (lang, region) = t.split_once('-').unwrap_or((t, "US"));
                    (2..=3).contains(&lang.len())
                        && (2..=4).contains(&region.len())
                        && (lang.bytes().chain(region.bytes())).all(|b| b.is_ascii_alphabetic())
                })
                && p.is_file()
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

#[derive(Debug)]
struct Cue {
    start: i64,
    end: i64,
    lines: Vec<String>,
}

#[derive(Default)]
pub struct Captions {
    cues: Vec<Cue>,
    longest: i64,
}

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

// Remove <i>, </font>, <00:01.000> and {\an8} codes, but keep "I <3 you".
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find(['<', '{']) {
        let (text, code) = rest.split_at(at);
        out.push_str(text);
        let close = if code.starts_with('<') { '>' } else { '}' };
        let end = code.find(close).filter(|&end| {
            let body = &code[1..end];
            if close == '}' {
                body.starts_with('\\')
            } else {
                body.starts_with(|c: char| c == '/' || c.is_ascii_alphabetic())
                    || timestamp(body).is_some()
            }
        });
        let skip = end.map_or(1, |end| end + 1);
        if end.is_none() {
            out.push_str(&code[..1]);
        }
        rest = &code[skip..];
    }
    out.push_str(rest);
    // Decode &amp; last so that &amp;lt; stays the text &lt;.
    for (name, ch) in [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&nbsp;", " "),
        ("&lrm;", ""),
        ("&rlm;", ""),
        ("&amp;", "&"),
        // The font has no ellipsis.
        ("…", "..."),
    ] {
        out = out.replace(name, ch);
    }
    out
}

// Older SRT files are usually Windows-1252. It matches Latin-1 apart from
// 0x80 to 0x9f, where only the punctuation the font can draw matters.
fn decode(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| {
        e.as_bytes()
            .iter()
            .map(|&b| match b {
                0x85 => '…',
                0x91 | 0x92 => '\'',
                0x93 | 0x94 => '"',
                0x96 | 0x97 => '-',
                0x80..=0x9f => '?',
                _ => b as char,
            })
            .collect()
    })
}

fn wrap(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let clean = plain(line);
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
        let mut bytes = Vec::new();
        if let Some(p) = &movie.track {
            const LIMIT: u64 = 2 * 1024 * 1024;
            if std::fs::File::open(p)
                .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
                .is_ok_and(|n| n <= LIMIT as usize)
            {
                return Self::parse(&decode(bytes));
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
        cues.sort_by_key(|c: &Cue| c.start);
        let longest = cues.iter().map(|c| c.end - c.start).max().unwrap_or(0);
        Self { cues, longest }
    }
    pub fn len(&self) -> usize {
        self.cues.len()
    }
    // Cues can overlap. Show every active one, and keep the newest lines if
    // together they need more than three.
    pub fn at(&self, time: i64) -> Vec<&str> {
        let end = self.cues.partition_point(|c| c.start <= time);
        let start = self
            .cues
            .partition_point(|c| c.start <= time.saturating_sub(self.longest));
        let mut lines: Vec<_> = self.cues[start..end]
            .iter()
            .filter(|c| time < c.end)
            .flat_map(|c| c.lines.iter().map(String::as_str))
            .collect();
        lines.drain(..lines.len().saturating_sub(3));
        lines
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
    fn overlapping_cues_stay_visible() {
        let c = Captions::parse(
            "00:00.000 --> 00:10.000\nlong\n\n00:02.000 --> 00:03.000\nshort\n\n00:09.000 --> 00:09.500\na\nb\nc\n",
        );
        assert_eq!(c.at(0), ["long"]);
        assert_eq!(c.at(2_500_000), ["long", "short"]);
        assert_eq!(c.at(5_000_000), ["long"]);
        assert_eq!(c.at(9_200_000), ["a", "b", "c"]);
        assert!(c.at(10_000_000).is_empty());
    }
    #[test]
    fn codes_are_removed_but_text_is_kept() {
        for (from, to) in [
            ("I <3 you so much", "I <3 you so much"),
            ("5 < 6 > 4 {ok}", "5 < 6 > 4 {ok}"),
            ("<i>Hi</i> <font color=\"red\">you</font>", "Hi you"),
            ("one <00:01.500>two", "one two"),
            ("{\\an8}Top", "Top"),
            ("Tom &amp; Jerry &lt;3", "Tom & Jerry <3"),
            ("&amp;lt;", "&lt;"),
            ("Wait…", "Wait..."),
            ("open <i", "open <i"),
            ("é<b>ü</b>{", "éü{"),
        ] {
            assert_eq!(plain(from), to);
        }
        assert_eq!(decode(b"Caf\xe9 \x93ok\x94".to_vec()), "Café \"ok\"");
        assert_eq!(decode("Café".into()), "Café");
    }
    #[test]
    fn language_tags_match() {
        let d = std::env::temp_dir().join(format!("cinema-tags-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let movie = d.join("Film.mp4");
        for f in ["Film.part2.srt", "Film 2.en.srt", "Film.english.srt"] {
            std::fs::write(d.join(f), "").unwrap()
        }
        assert_eq!(tagged(&movie), None);
        for f in ["Film.pt-BR.vtt", "Film.en.srt"] {
            std::fs::write(d.join(f), "").unwrap()
        }
        assert_eq!(tagged(&movie), Some(d.join("Film.en.srt")));
        std::fs::write(d.join("Film.srt"), "").unwrap();
        assert_eq!(local(movie).track, Some(d.join("Film.srt")));
        std::fs::remove_dir_all(d).unwrap()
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
