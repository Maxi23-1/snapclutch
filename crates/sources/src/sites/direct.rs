//! Links no other module knows: sound and video files, and the many sites yt-dlp supports.

use reqwest::Url;
use serde_json::Value;

use super::{host_is, number_at, path_parts, text_at, Context, Counter, Place};
use crate::net::{parse_public, Headers};
use crate::text::{percent_decode, without_extension};
use crate::{Hit, ImportTrack, LinkImport, SourceError, SourceId};

const MAX_PLAYLIST: usize = 200;
const EXTENSIONS: [&str; 13] = [
    "mp3", "m4a", "aac", "ogg", "oga", "opus", "webm", "flac", "wav", "mp4", "m4v", "mov", "mkv",
];
/// Sites that yt-dlp knows well. Looking at their pages first would only take time.
const KNOWN: [&str; 11] = [
    "x.com",
    "twitter.com",
    "reddit.com",
    "redd.it",
    "twitch.tv",
    "medal.tv",
    "streamable.com",
    "kick.com",
    "vimeo.com",
    "facebook.com",
    "bsky.app",
];

pub(super) fn locate(hit: &Hit) -> Result<Place, SourceError> {
    match &hit.audio_url {
        Some(link) => Ok(Place::Http {
            url: parse_public(link)?,
            headers: Headers::new(),
            page: None,
        }),
        None => Ok(Place::YtDlp {
            page: parse_public(&hit.page_url)?,
            because: None,
        }),
    }
}

pub(super) async fn read(
    ctx: &Context,
    url: &Url,
    found: Counter<'_>,
) -> Result<LinkImport, SourceError> {
    if KNOWN.iter().any(|site| host_is(url, site)) {
        return with_ytdlp(ctx, url, found).await;
    }
    let answer = ctx.http.open(url).await;
    if let Ok(answer) = &answer {
        if is_media(&answer.content_type(), url) {
            return Ok(LinkImport::single("Link", file(url)));
        }
    }
    // Some sites refuse everything but browsers, which yt-dlp knows how to handle.
    let refused = match answer {
        Ok(_) | Err(SourceError::Blocked) => None,
        Err(error @ (SourceError::Offline | SourceError::Unsupported(_))) => return Err(error),
        Err(error) => Some(error),
    };
    match with_ytdlp(ctx, url, found).await {
        Err(SourceError::Unsupported(_)) if refused.is_some() => {
            Err(refused.unwrap_or(SourceError::NotFound))
        }
        result => result,
    }
}

fn is_media(content_type: &str, url: &Url) -> bool {
    let untyped = matches!(
        content_type,
        "" | "application/octet-stream" | "binary/octet-stream" | "application/ogg"
    );
    let is_typed = content_type.starts_with("audio/") || content_type.starts_with("video/");
    is_typed && !content_type.contains("mpegurl") || untyped && has_media_extension(url)
}

fn has_media_extension(url: &Url) -> bool {
    let extension = url
        .path()
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_lowercase());
    extension.is_some_and(|extension| EXTENSIONS.contains(&extension.as_str()))
}

fn file(url: &Url) -> Hit {
    let name = path_parts(url).last().map(|name| percent_decode(name));
    let name = name.unwrap_or_else(|| url.host_str().unwrap_or("sound").to_owned());
    let title = without_extension(&name).replace('_', " ");
    Hit {
        source: SourceId::Link,
        id: url.to_string(),
        title: title.trim().to_owned(),
        author: None,
        duration: None,
        page_url: url.to_string(),
        audio_url: Some(url.to_string()),
        thumbnail: None,
        license: None,
    }
}

pub(super) async fn with_ytdlp(
    ctx: &Context,
    url: &Url,
    found: Counter<'_>,
) -> Result<LinkImport, SourceError> {
    let range = format!("1:{MAX_PLAYLIST}");
    let extra = [
        "--flat-playlist",
        "--playlist-items",
        &range,
        "--ignore-no-formats-error",
    ];
    let items = ctx.ytdlp.list(url.as_str(), &extra, found).await?;
    let first = items.first().ok_or(SourceError::NotFound)?;
    let service = text_at(first, "/extractor_key").unwrap_or_else(|| "Link".into());
    let tracks: Vec<ImportTrack> = items
        .iter()
        .filter_map(parse_item)
        .map(Into::into)
        .collect();
    match text_at(first, "/playlist_title").or_else(|| text_at(first, "/playlist_id")) {
        Some(title) => Ok(LinkImport {
            truncated: items.len() == MAX_PLAYLIST,
            ..LinkImport::playlist(&service, title, tracks)
        }),
        None => {
            let track = tracks.into_iter().next().ok_or(SourceError::NotFound)?;
            Ok(LinkImport::single(&service, track))
        }
    }
}

/// The same for a site that has a name of its own here.
pub(super) async fn list(
    ctx: &Context,
    url: &Url,
    source: SourceId,
    found: Counter<'_>,
) -> Result<LinkImport, SourceError> {
    let mut import = with_ytdlp(ctx, url, found).await?;
    for hit in import.tracks.iter_mut().filter_map(|it| it.hit.as_mut()) {
        hit.source = source;
    }
    Ok(import)
}

fn parse_item(item: &Value) -> Option<Hit> {
    let page = text_at(item, "/webpage_url").or_else(|| text_at(item, "/url"))?;
    let page = parse_public(&page).ok()?;
    let id = text_at(item, "/id")?;
    Some(Hit {
        source: SourceId::Link,
        title: title(item).unwrap_or_else(|| id.clone()),
        author: text_at(item, "/uploader"),
        duration: number_at(item, "/duration").map(|seconds| seconds as f32),
        page_url: page.into(),
        audio_url: None,
        thumbnail: text_at(item, "/thumbnail"),
        license: text_at(item, "/license"),
        id,
    })
}

/// Some sites have no titles, for which yt-dlp says "Video by someone".
fn title(item: &Value) -> Option<String> {
    let title = text_at(item, "/title");
    let is_made_up = |title: &String| title.starts_with("Video by ");
    if title.as_ref().is_none_or(is_made_up) {
        let about = text_at(item, "/description");
        let line = about.and_then(|about| about.lines().next().map(|it| it.trim().to_owned()));
        return line.filter(|line| !line.is_empty()).or(title);
    }
    title
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_files() {
        let page = Url::parse("https://example.com/listen").unwrap();
        let audio = Url::parse("https://example.com/a/My_air%20horn.v2.MP3?x=1").unwrap();
        assert!(is_media("audio/mpeg", &page));
        assert!(is_media("application/octet-stream", &audio));
        assert!(!is_media("application/octet-stream", &page));
        assert!(!is_media("text/html", &audio));
        assert!(!is_media("audio/x-mpegurl", &page));
        assert!(is_media("video/mp4", &page));
        assert_eq!(file(&audio).title, "My air horn.v2");
    }

    #[test]
    fn finds_titles_where_there_are_none() {
        let title = |title: &str, about: &str| {
            let item = serde_json::json!({ "title": title, "description": about });
            super::title(&item)
        };
        assert_eq!(title("Horn", "Loud").as_deref(), Some("Horn"));
        let post = title("Video by someone", "What a day\n#fun");
        assert_eq!(post.as_deref(), Some("What a day"));
        assert_eq!(title("Video by a", "").as_deref(), Some("Video by a"));
    }
}
