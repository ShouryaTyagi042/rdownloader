//! Automatic categories. File type decides first (images and documents by
//! extension, video and audio by the streams ffprobe finds, falling back to
//! the extension); hints from the title, playlist and site then refine video
//! into courses and audio into podcasts. Users can override the result.

use super::{Category, ProbeInfo};
use crate::download::DownloadOrigin;

/// Everything the rules look at.
#[derive(Debug, Clone, Default)]
pub struct CategoryInput<'a> {
    pub extension: Option<&'a str>,
    pub probe: Option<&'a ProbeInfo>,
    pub title: &'a str,
    pub url: &'a str,
    pub page_url: Option<&'a str>,
    pub extractor: Option<&'a str>,
    pub playlist_title: Option<&'a str>,
    pub origin: Option<DownloadOrigin>,
}

const IMAGE: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "bmp", "tif", "tiff", "svg", "avif", "ico",
];
const DOCUMENT: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "txt", "md",
    "csv", "epub", "mobi", "pages", "numbers", "key", "tex", "json", "xml", "html", "htm",
];
const VIDEO: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "m4v", "flv", "wmv", "mpg", "mpeg", "ts", "3gp", "ogv",
];
const AUDIO: &[&str] = &[
    "mp3", "m4a", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "aif", "aiff", "alac", "m4b",
];

const COURSE_WORDS: &[&str] = &[
    "course",
    "courses",
    "lesson",
    "lessons",
    "lecture",
    "lectures",
    "tutorial",
    "tutorials",
    "module",
    "class",
    "chapter",
    "bootcamp",
    "masterclass",
    "workshop",
    "curriculum",
];
const COURSE_HOSTS: &[&str] = &[
    "udemy.com",
    "coursera.org",
    "edx.org",
    "khanacademy.org",
    "skillshare.com",
    "pluralsight.com",
    "egghead.io",
    "frontendmasters.com",
    "teachable.com",
    "thinkific.com",
    "domestika.org",
    "masterclass.com",
    "ocw.mit.edu",
];
const PODCAST_HOSTS: &[&str] = &[
    "podcasts.apple.com",
    "anchor.fm",
    "podbean.com",
    "buzzsprout.com",
    "libsyn.com",
    "simplecast.com",
    "megaphone.fm",
    "transistor.fm",
    "spreaker.com",
    "overcast.fm",
    "pca.st",
    "castbox.fm",
    "iheart.com",
    "podcastaddict.com",
];

#[must_use]
pub fn categorize(input: &CategoryInput<'_>) -> Category {
    let ext = input.extension.map(str::to_ascii_lowercase);
    let ext = ext.as_deref();
    if ext.is_some_and(|e| IMAGE.contains(&e)) {
        return Category::Image;
    }
    if ext.is_some_and(|e| DOCUMENT.contains(&e)) {
        return Category::Document;
    }
    let (video, audio) = match input.probe {
        Some(p) => (p.video.is_some(), p.audio_codec.is_some()),
        None => (
            ext.is_some_and(|e| VIDEO.contains(&e)),
            ext.is_some_and(|e| AUDIO.contains(&e)),
        ),
    };
    if video {
        return if is_course(input) {
            Category::Course
        } else {
            Category::Video
        };
    }
    if audio {
        return if is_podcast(input) {
            Category::Podcast
        } else {
            Category::Audio
        };
    }
    Category::Other
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

fn has_word(text: &str, list: &[&str]) -> bool {
    words(text).any(|w| list.contains(&w.as_str()))
}

fn host_matches(url: &str, hosts: &[&str]) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let full = format!("{host}{}", parsed.path());
    hosts.iter().any(|h| {
        host == *h || host.ends_with(&format!(".{h}")) || (h.contains('/') && full.starts_with(h))
    })
}

fn urls<'a>(input: &'a CategoryInput<'a>) -> impl Iterator<Item = &'a str> {
    std::iter::once(input.url).chain(input.page_url)
}

fn is_course(input: &CategoryInput<'_>) -> bool {
    urls(input).any(|u| host_matches(u, COURSE_HOSTS))
        || input
            .playlist_title
            .is_some_and(|t| has_word(t, COURSE_WORDS))
        || has_word(input.title, &["lecture", "lesson", "tutorial", "course"])
}

fn is_podcast(input: &CategoryInput<'_>) -> bool {
    let mentions = |t: &str| {
        let lower = t.to_lowercase();
        lower.contains("podcast")
            || words(t).collect::<Vec<_>>().windows(2).any(|w| {
                (w[0] == "episode" || w[0] == "ep") && w[1].chars().all(|c| c.is_ascii_digit())
            })
    };
    urls(input).any(|u| host_matches(u, PODCAST_HOSTS) || u.to_lowercase().contains("podcast"))
        || mentions(input.title)
        || input.playlist_title.is_some_and(mentions)
        || input
            .extractor
            .is_some_and(|e| e.to_lowercase().contains("podcast"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::VideoStream;

    fn video_probe() -> ProbeInfo {
        ProbeInfo {
            video: Some(VideoStream::default()),
            audio_codec: Some("aac".into()),
            ..ProbeInfo::default()
        }
    }

    fn audio_probe() -> ProbeInfo {
        ProbeInfo {
            audio_codec: Some("mp3".into()),
            has_cover: true,
            ..ProbeInfo::default()
        }
    }

    fn input<'a>(ext: &'a str, probe: Option<&'a ProbeInfo>, title: &'a str) -> CategoryInput<'a> {
        CategoryInput {
            extension: Some(ext),
            probe,
            title,
            url: "https://example.com/file",
            ..CategoryInput::default()
        }
    }

    #[test]
    fn file_types_come_first() {
        assert_eq!(categorize(&input("JPG", None, "x")), Category::Image);
        assert_eq!(
            categorize(&input("pdf", None, "Lecture notes")),
            Category::Document
        );
        assert_eq!(categorize(&input("zip", None, "x")), Category::Other);
        assert_eq!(categorize(&input("dmg", None, "x")), Category::Other);
    }

    #[test]
    fn streams_decide_between_video_and_audio() {
        let v = video_probe();
        let a = audio_probe();
        // A .webm holding only audio is audio; cover art doesn't make video.
        assert_eq!(
            categorize(&input("webm", Some(&a), "Song")),
            Category::Audio
        );
        assert_eq!(
            categorize(&input("mkv", Some(&v), "Movie")),
            Category::Video
        );
        let nothing = ProbeInfo::default();
        assert_eq!(
            categorize(&input("mp4", Some(&nothing), "x")),
            Category::Other
        );
    }

    #[test]
    fn extension_is_the_fallback_without_ffprobe() {
        assert_eq!(categorize(&input("mp4", None, "x")), Category::Video);
        assert_eq!(categorize(&input("flac", None, "x")), Category::Audio);
    }

    #[test]
    fn courses_from_playlist_title_site_or_title() {
        let v = video_probe();
        let mut i = input("mp4", Some(&v), "01 - Ownership");
        i.playlist_title = Some("Rust Course for Beginners");
        assert_eq!(categorize(&i), Category::Course);

        let mut i = input("mp4", Some(&v), "Intro");
        i.page_url = Some("https://www.udemy.com/course/rust/learn/lecture/1");
        assert_eq!(categorize(&i), Category::Course);

        assert_eq!(
            categorize(&input("mp4", Some(&v), "Lecture 3: Lifetimes")),
            Category::Course
        );
        // "Classic" isn't "class".
        assert_eq!(
            categorize(&input("mp4", Some(&v), "Classic cars")),
            Category::Video
        );
    }

    #[test]
    fn podcasts_from_words_or_hosts() {
        let a = audio_probe();
        assert_eq!(
            categorize(&input("mp3", Some(&a), "The Changelog Podcast")),
            Category::Podcast
        );
        assert_eq!(
            categorize(&input("mp3", Some(&a), "Episode 42 - Rust")),
            Category::Podcast
        );
        assert_eq!(
            categorize(&input("mp3", Some(&a), "Ep 7: Hello")),
            Category::Podcast
        );
        let mut i = input("m4a", Some(&a), "Interview");
        i.url = "https://traffic.libsyn.com/show/ep.m4a";
        assert_eq!(categorize(&i), Category::Podcast);
        assert_eq!(
            categorize(&input("mp3", Some(&a), "Episodes of joy")),
            Category::Audio
        );
    }
}
