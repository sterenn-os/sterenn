// What the video tool says, read: the formats a page offers (and what each
// height would weigh), the list a video is in, why it gave up, and the
// options that ask it for a height. Nothing here runs it.

use crate::downloads_files as files;
use serde_json::Value;
use sterenn_core::downloads_list::{self as list, Problem, QUALITIES};

/// Videos in one list, at most
pub const MOST_LIST: usize = 100;

/// A video of a list, as the list gives it
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub link: String,
    pub title: String,
    pub duration: Option<u64>,
}

/// A format the site offers
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Format {
    height: Option<u64>,
    video: bool,
    audio: bool,
    /// H.264 and AAC: what an MP4 holds everywhere
    avc: bool,
    aac: bool,
    size: Option<u64>,
    /// Kilobits a second
    rate: f64,
}

pub fn formats(info: &Value) -> Vec<Format> {
    let duration = info.get("duration").and_then(Value::as_f64);
    info.get("formats")
        .and_then(Value::as_array)
        .map(|formats| {
            formats
                .iter()
                .map(|format| {
                    let codec = |key: &str| {
                        format
                            .get(key)
                            .and_then(Value::as_str)
                            .unwrap_or("none")
                            .to_ascii_lowercase()
                    };
                    let (vcodec, acodec) = (codec("vcodec"), codec("acodec"));
                    let rate = format.get("tbr").and_then(Value::as_f64).unwrap_or(0.0);
                    let size = ["filesize", "filesize_approx"]
                        .iter()
                        .find_map(|key| format.get(*key).and_then(Value::as_u64))
                        .or_else(|| {
                            duration
                                .filter(|_| rate > 0.0)
                                .map(|seconds| (rate * 125.0 * seconds) as u64)
                        });
                    Format {
                        height: format.get("height").and_then(Value::as_u64),
                        video: vcodec != "none",
                        audio: acodec != "none",
                        avc: vcodec.starts_with("avc"),
                        aac: acodec.starts_with("mp4a"),
                        size,
                        rate,
                    }
                })
                .filter(|format| format.video || format.audio)
                .collect()
        })
        .unwrap_or_default()
}

/// The picture the tool would take for a height (None: the sharpest),
/// as its sort does: the sharpest not above it, H.264 first
fn pick(formats: &[Format], most: Option<u64>) -> Option<&Format> {
    let pictures: Vec<&Format> = formats
        .iter()
        .filter(|f| f.video && f.height.is_some())
        .collect();
    let best = pictures
        .iter()
        .filter(|f| most.is_none_or(|most| f.height.unwrap_or(0) <= most))
        .max_by_key(|f| (f.height, f.avc, (f.rate * 10.0) as u64));
    match best {
        Some(best) => Some(*best),
        None => pictures.iter().min_by_key(|f| f.height).copied(),
    }
}

/// The sound alone the tool would take: AAC first, then the best
fn sound(formats: &[Format]) -> Option<&Format> {
    formats
        .iter()
        .filter(|f| f.audio && !f.video)
        .max_by_key(|f| (f.aac, (f.rate * 10.0) as u64))
}

/// What each of QUALITIES would weigh
pub fn sizes(formats: &[Format]) -> Vec<Option<u64>> {
    QUALITIES
        .iter()
        .map(|quality| {
            if *quality == "sound" {
                return sound(formats)
                    .or_else(|| pick(formats, None))
                    .and_then(|f| f.size);
            }
            let picture = pick(formats, quality.parse().ok())?;
            if picture.audio {
                picture.size
            } else {
                let sound = sound(formats).and_then(|f| f.size).unwrap_or(0);
                Some(picture.size?.saturating_add(sound))
            }
        })
        .collect()
}

/// The sharpest height the page offers
pub fn top(formats: &[Format]) -> Option<u64> {
    formats
        .iter()
        .filter(|f| f.video)
        .filter_map(|f| f.height)
        .max()
}

/// The tool's options for a height: the sharpest not above it, H.264 and
/// AAC first (an MP4 that plays everywhere), else what comes, in MKV. The
/// sound alone as the site has it, never converted
pub fn format_options(quality: &str) -> Vec<String> {
    let sort = match quality {
        "sound" => {
            return [
                "-f",
                "ba/b",
                "-S",
                "+acodec:m4a",
                "-x",
                "--audio-format",
                "best",
            ]
            .iter()
            .map(|option| (*option).to_owned())
            .collect();
        }
        "best" => "res,+codec:avc:m4a".to_owned(),
        height => format!(
            "res:{},+codec:avc:m4a",
            height.parse::<u64>().unwrap_or(1080)
        ),
    };
    vec![
        "-f".into(),
        "bv*+ba/b".into(),
        "-S".into(),
        sort,
        "--merge-output-format".into(),
        "mp4/mkv".into(),
    ]
}

/// Why the tool gave up
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GaveUp {
    Offline,
    /// The site asks to slow down
    Slow,
    /// The site changed its pages: a new version of the tool may read them
    Changed,
    Full,
    Problem(Problem),
}

/// Why, from its last words (a child's account never gets what is marked
/// for adults)
pub fn classify(said: &str, child: bool) -> GaveUp {
    let said = said.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|word| said.contains(word));
    if any(&[
        "http error 429",
        "too many requests",
        "rate-limit",
        "rate limit",
    ]) {
        GaveUp::Slow
    } else if any(&["drm"]) {
        GaveUp::Problem(Problem::Protected)
    } else if any(&[
        "confirm your age",
        "age-restricted",
        "age restricted",
        "age limit",
        "inappropriate for some users",
    ]) {
        GaveUp::Problem(if child {
            Problem::Adult
        } else {
            Problem::SignIn
        })
    } else if any(&[
        "sign in",
        "log in",
        "login required",
        "--cookies",
        "members-only",
        "private video",
        "registered users",
        "requires authentication",
        "subscri",
        "premium",
    ]) {
        GaveUp::Problem(Problem::SignIn)
    } else if any(&[
        "live event will begin",
        "premieres in",
        "is_live",
        "is live",
        "live stream",
        "this live event",
        "upcoming",
    ]) {
        GaveUp::Problem(Problem::Live)
    } else if any(&[
        "your country",
        "geo restrict",
        "geo-restrict",
        "from your location",
    ]) {
        GaveUp::Problem(Problem::Country)
    } else if any(&[
        "video unavailable",
        "has been removed",
        "no longer available",
        "http error 404",
        "http error 410",
        "has been terminated",
        "does not exist",
    ]) {
        GaveUp::Problem(Problem::Missing)
    } else if any(&["no space left", "errno 28"]) {
        GaveUp::Full
    } else if any(&[
        "unable to download webpage",
        "timed out",
        "connection refused",
        "connection reset",
        "name or service not known",
        "name resolution",
        "network is unreachable",
        "failed to resolve",
        "remote end closed",
        "no route to host",
    ]) {
        GaveUp::Offline
    } else if any(&["unsupported url"]) {
        GaveUp::Problem(Problem::NoVideo)
    } else {
        // "Unable to extract", "nsig extraction failed", "Requested format
        // is not available", a 403 on its pieces...: most often the site
        // changed and the tool lags behind
        GaveUp::Changed
    }
}

pub fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

/// A list's title and its videos (only web links), from the tool's flat
/// list
pub fn list_entries(value: &Value) -> (String, Vec<Entry>) {
    if value.get("_type").and_then(Value::as_str) != Some("playlist") {
        return (String::new(), Vec::new());
    }
    // Several videos of one page share its link: only its first is had
    let mut seen = std::collections::HashSet::new();
    let entries = value
        .get("entries")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| {
                    let link = ["url", "webpage_url"]
                        .iter()
                        .map(|key| text(entry, key))
                        .find(|link| list::is_web_link(link))
                        .filter(|link| seen.insert(link.clone()))?;
                    Some(Entry {
                        link,
                        title: text(entry, "title"),
                        duration: entry
                            .get("duration")
                            .and_then(Value::as_f64)
                            .map(|d| d as u64),
                    })
                })
                .take(MOST_LIST)
                .collect()
        })
        .unwrap_or_default();
    (text(value, "title"), entries)
}

/// The file's name for a video: its title, cleaned as any name, with the
/// extension it most likely gets
pub fn name_for(title: &str, sound: bool) -> String {
    let title = title.replace(['/', '\\'], "-");
    let title = if title.trim().is_empty() {
        "video"
    } else {
        title.trim()
    };
    files::clean_name(&format!("{title}.{}", if sound { "m4a" } else { "mp4" }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn format(height: Option<u64>, video: bool, audio: bool, avc: bool, size: u64) -> Format {
        Format {
            height,
            video,
            audio,
            avc,
            aac: audio && !video,
            size: Some(size),
            rate: size as f64 / 1000.0,
        }
    }

    #[test]
    fn heights_and_sizes() {
        let formats = vec![
            format(Some(2160), true, false, false, 4_000),
            format(Some(1080), true, false, true, 1_000),
            format(Some(1080), true, false, false, 900),
            format(Some(720), true, false, true, 500),
            format(None, false, true, false, 50),
        ];
        assert_eq!(top(&formats), Some(2160));
        // H.264 first at the same height
        assert!(pick(&formats, Some(1080)).unwrap().avc);
        // A height the page does not reach gets its lowest
        assert_eq!(pick(&formats, Some(480)).unwrap().height, Some(720));
        assert_eq!(
            sizes(&formats),
            vec![Some(4_050), Some(1_050), Some(550), Some(550), Some(50)]
        );
        assert_eq!(format_options("720")[3], "res:720,+codec:avc:m4a");
        assert_eq!(format_options("best")[3], "res,+codec:avc:m4a");
        assert!(format_options("sound").contains(&"-x".to_owned()));
        // From the tool's own words: a size from the bit rate and length
        let info = json!({
            "duration": 10.0,
            "formats": [
                { "vcodec": "avc1.64001f", "acodec": "none", "height": 720, "tbr": 2642.0 },
                { "vcodec": "none", "acodec": "mp4a.40.2", "tbr": 128.0 },
                { "vcodec": "none", "acodec": "none" },
            ],
        });
        let read = super::formats(&info);
        assert_eq!(read.len(), 2);
        assert_eq!(sizes(&read)[2], Some(3_302_500 + 160_000));
        // Whatever sizes a site claims
        let huge = [
            format(Some(720), true, false, true, u64::MAX),
            format(None, false, true, false, 1),
        ];
        assert_eq!(sizes(&huge)[2], Some(u64::MAX));
    }

    #[test]
    fn what_the_tool_says() {
        let said = |text: &str| classify(text, false);
        assert_eq!(
            said("ERROR: [x] abc: HTTP Error 429: Too Many Requests"),
            GaveUp::Slow
        );
        assert_eq!(
            said("ERROR: [x] abc: This video is DRM protected"),
            GaveUp::Problem(Problem::Protected)
        );
        assert_eq!(
            said("ERROR: Sign in to confirm your age"),
            GaveUp::Problem(Problem::SignIn)
        );
        assert_eq!(
            classify("ERROR: Sign in to confirm your age", true),
            GaveUp::Problem(Problem::Adult)
        );
        assert_eq!(
            said("ERROR: Private video. Sign in"),
            GaveUp::Problem(Problem::SignIn)
        );
        assert_eq!(
            said("ERROR: This live event will begin in 3 hours"),
            GaveUp::Problem(Problem::Live)
        );
        assert_eq!(
            said("ERROR: The uploader has not made this video available in your country"),
            GaveUp::Problem(Problem::Country)
        );
        assert_eq!(
            said("ERROR: Video unavailable"),
            GaveUp::Problem(Problem::Missing)
        );
        assert_eq!(
            said(
                "ERROR: Unable to download webpage: <urlopen error [Errno -3] Temporary failure in name resolution>"
            ),
            GaveUp::Offline
        );
        assert_eq!(
            said("ERROR: Unsupported URL: https://example.org/"),
            GaveUp::Problem(Problem::NoVideo)
        );
        assert_eq!(
            said("ERROR: [x] abc: nsig extraction failed"),
            GaveUp::Changed
        );
    }

    #[test]
    fn names_from_titles() {
        assert_eq!(name_for("  ", true), "video.m4a");
        // Never a folder of its own, never hidden
        let name = name_for("../../.bashrc", false);
        assert!(!name.contains('/') && !name.starts_with('.'));
        assert!(name.ends_with(".mp4"));
        assert!(!name_for("AC/DC: live", false).contains('/'));
        assert!(name_for(&"é".repeat(300), false).ends_with(".mp4"));
    }

    #[test]
    fn lists() {
        let value = json!({
            "_type": "playlist",
            "title": "Sky nights",
            "entries": [
                { "url": "https://videos.example.org/a", "title": "A", "duration": 60.0 },
                { "url": "javascript:alert(1)", "title": "B" },
                { "url": "https://videos.example.org/c", "title": "C" },
                { "webpage_url": "https://videos.example.org/c", "title": "C again" },
            ],
        });
        let (title, entries) = list_entries(&value);
        assert_eq!(title, "Sky nights");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].duration, Some(60));
        assert!(list_entries(&json!({ "_type": "video" })).1.is_empty());
    }
}
