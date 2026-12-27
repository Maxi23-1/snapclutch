//! Every TikTok page carries the addresses of its video. They are only good together with a cookie
//! that the page hands to every visitor. yt-dlp steps in when the site wants a puzzle solved first.
//!
//! Its search stays empty for visitors without an account.

use std::time::Duration;

use reqwest::Url;
use serde_json::Value;

use super::{
    direct, host_is, list_at, number_at, path_parts, text_at, Context, Counter, LinkReader, Place,
    Site, Task,
};
use crate::net::{parse_public, too_large, Cache, Headers};
use crate::quality::{Codec, Quality, MAX_VIDEO_BYTES};
use crate::text::between;
use crate::ytdlp::MAX_AUDIO_BYTES;
use crate::{Hit, LinkImport, SearchPage, SourceError, SourceId, SourceInfo, Want};

const NAME: &str = "TikTok";
const SITE: &str = "https://www.tiktok.com/";
const DATA: &str = "<script id=\"__UNIVERSAL_DATA_FOR_REHYDRATION__\" type=\"application/json\">";
const COOKIE: &str = "tt_chain_token";
/// Private, or only for people with an account.
const HIDDEN: [i64; 2] = [10216, 10222];

/// Posts that were looked at a moment ago, by id. Saves loading the page twice.
pub(crate) struct Posts(Cache<String, Post>);

impl Default for Posts {
    fn default() -> Self {
        Self(Cache::new(100, Duration::from_secs(1800)))
    }
}

#[derive(Clone)]
struct Post {
    hit: Hit,
    versions: Vec<Version>,
    /// Of a post with pictures instead of a video.
    music: Option<String>,
    cookie: String,
}

#[derive(Clone)]
struct Version {
    quality: Quality,
    bytes: u64,
    url: String,
}

pub(super) struct TikTok;

impl Site for TikTok {
    fn info(&self) -> SourceInfo {
        SourceInfo {
            id: SourceId::TikTok,
            name: NAME,
            has_trending: false,
            has_video: true,
            has_search: false,
        }
    }

    fn search<'a>(&'a self, _: &'a Context, _: &'a str, _: u32) -> Task<'a, SearchPage> {
        Box::pin(async { Err(SourceError::Unsupported("searching TikTok".into())) })
    }

    fn locate<'a>(&'a self, ctx: &'a Context, hit: &'a Hit, want: Want) -> Task<'a, Place> {
        Box::pin(async move {
            let page = parse_public(&hit.page_url)?;
            if !host_is(&page, "tiktok.com") {
                return Err(SourceError::NotFound);
            }
            let post = match ctx.tiktok.0.get(&hit.id) {
                Some(post) => Ok(post),
                None => open(ctx, &page).await,
            };
            match post.and_then(|post| choose(&post, want)) {
                Ok((url, headers)) => Ok(Place::Http {
                    url,
                    headers,
                    page: Some(page),
                }),
                Err(error) if is_settled(&error) => Err(error),
                Err(error) => Ok(Place::YtDlp {
                    page,
                    because: Some(error),
                }),
            }
        })
    }
}

/// Nobody else would get further.
fn is_settled(error: &SourceError) -> bool {
    use SourceError::*;
    matches!(error, Offline | NotFound | Unsupported(_))
}

fn choose(post: &Post, want: Want) -> Result<(Url, Headers), SourceError> {
    let link = match want {
        // All versions sound the same.
        Want::Sound => {
            let smallest = post.versions.iter().min_by_key(|version| version.bytes);
            let link = match smallest {
                Some(version) if version.bytes > MAX_AUDIO_BYTES => {
                    return Err(too_large(MAX_AUDIO_BYTES));
                }
                Some(version) => Some(&version.url),
                None => post.music.as_ref(),
            };
            link.ok_or(SourceError::NotFound)?
        }
        Want::Video { max_height } => {
            let fits = |version: &&Version| version.bytes <= MAX_VIDEO_BYTES;
            let best = post.versions.iter().filter(fits);
            let best = best.min_by_key(|version| version.quality.rank(max_height));
            let best = best.ok_or_else(|| SourceError::Unsupported("no video here".into()))?;
            &best.url
        }
    };
    let headers = vec![
        ("referer", SITE.to_owned()),
        ("cookie", post.cookie.clone()),
    ];
    Ok((parse_public(link)?, headers))
}

async fn open(ctx: &Context, url: &Url) -> Result<Post, SourceError> {
    let page = ctx.http.visit(url).await?;
    if !host_is(&page.url, "tiktok.com") {
        return Err(SourceError::NotFound);
    }
    let cookie = page.cookie(COOKIE).unwrap_or_default().to_owned();
    let post = parse_page(&page.html, cookie)?;
    ctx.tiktok.0.put(post.hit.id.clone(), post.clone());
    Ok(post)
}

fn parse_page(html: &str, cookie: String) -> Result<Post, SourceError> {
    // Without the data it is the page with the puzzle.
    let data = between(html, DATA, "</script>").ok_or(SourceError::Blocked)?;
    let changed = || SourceError::Changed(NAME.into());
    let data: Value = serde_json::from_str(data).map_err(|_| changed())?;
    let detail = data
        .pointer("/__DEFAULT_SCOPE__/webapp.video-detail")
        .ok_or_else(changed)?;
    match detail["statusCode"].as_i64() {
        Some(status) if HIDDEN.contains(&status) => return Err(SourceError::NotFound),
        // Also says so if it does not like the country or the connection.
        Some(status) if status != 0 => return Err(SourceError::Blocked),
        _ => {}
    }
    let item = detail.pointer("/itemInfo/itemStruct").ok_or_else(changed)?;
    parse_post(item, cookie).ok_or_else(changed)
}

fn parse_post(item: &Value, cookie: String) -> Option<Post> {
    let id = text_at(item, "/id").filter(|id| is_id(id))?;
    let name = text_at(item, "/author/uniqueId")?;
    let author = text_at(item, "/author/nickname").unwrap_or_else(|| name.clone());
    let video = &item["video"];
    let versions: Vec<_> = list_at(video, "/bitrateInfo")
        .iter()
        .filter_map(parse_version)
        .collect();
    let music = text_at(item, "/music/playUrl");
    let is_pictures = item.get("imagePost").is_some();
    if versions.is_empty() && !is_pictures {
        return None;
    }
    let title = text_at(item, "/desc").unwrap_or_else(|| format!("{NAME} - {author}"));
    let kind = if is_pictures { "photo" } else { "video" };
    Some(Post {
        hit: Hit {
            source: SourceId::TikTok,
            page_url: format!("{SITE}@{name}/{kind}/{id}"),
            id,
            title,
            author: Some(author),
            duration: number_at(video, "/duration")
                .filter(|seconds| *seconds > 0.0)
                .map(|seconds| seconds as f32),
            audio_url: None,
            thumbnail: text_at(video, "/cover"),
            license: None,
        },
        versions,
        music,
        cookie,
    })
}

fn parse_version(version: &Value) -> Option<Version> {
    let file = &version["PlayAddr"];
    // A number in one place and text in another.
    let bytes = match &file["DataSize"] {
        Value::String(text) => text.parse().ok()?,
        number => number.as_u64()?,
    };
    let number = |value: &Value| value.as_u64().unwrap_or(0);
    Some(Version {
        quality: Quality {
            codec: Codec::named(version["CodecType"].as_str()?),
            width: number(&file["Width"]),
            height: number(&file["Height"]),
            fps: number(&version["BitrateFPS"]),
            bitrate: number(&version["Bitrate"]),
            in_pieces: false,
            hdr: false,
        },
        bytes,
        url: text_at(file, "/UrlList/0")?,
    })
}

fn is_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())
}

/// Links to one post, and the short ones that the app makes. The rest are people and collections.
fn is_post(url: &Url) -> bool {
    let parts = path_parts(url);
    let named = parts
        .windows(2)
        .any(|pair| matches!(pair[0], "video" | "photo") && is_id(pair[1]));
    let short = host_is(url, "vm.tiktok.com") || host_is(url, "vt.tiktok.com");
    named || short || parts.first() == Some(&"t")
}

impl LinkReader for TikTok {
    fn accepts(&self, url: &Url) -> bool {
        host_is(url, "tiktok.com")
    }

    fn read<'a>(
        &'a self,
        ctx: &'a Context,
        url: &'a Url,
        found: Counter<'a>,
    ) -> Task<'a, LinkImport> {
        Box::pin(async move {
            let error = if is_post(url) {
                match open(ctx, url).await {
                    Ok(post) => return Ok(LinkImport::single(NAME, post.hit)),
                    Err(error) if is_settled(&error) => return Err(error),
                    Err(error) => Some(error),
                }
            } else {
                None
            };
            match direct::list(ctx, url, SourceId::TikTok, found).await {
                // Says more than that the tools are missing.
                Err(SourceError::NeedsTools) if error == Some(SourceError::Timeout) => {
                    Err(SourceError::Timeout)
                }
                result => result,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page(status: i64, item: Value) -> String {
        let data = json!({ "__DEFAULT_SCOPE__": { "webapp.video-detail": {
            "statusCode": status, "itemInfo": { "itemStruct": item } } } });
        format!("<html>{DATA}{data}</script></html>")
    }

    fn version(codec: &str, width: u64, bytes: Value) -> Value {
        json!({ "CodecType": codec, "Bitrate": 1000, "BitrateFPS": 30, "PlayAddr": {
            "DataSize": bytes, "Width": width, "Height": width * 16 / 9,
            "UrlList": [format!("https://v16.tiktok.com/{codec}-{width}"), "https://x"] } })
    }

    fn post() -> Value {
        json!({
            "id": "6742501081818877190", "desc": "Backwards #fun",
            "author": { "uniqueId": "someone", "nickname": "Some One" },
            "video": { "duration": 27, "cover": "https://p16.tiktokcdn.com/c", "bitrateInfo": [
                version("h265_hvc1", 1080, json!(900)),
                version("h264", 720, json!("800")),
                version("h264", 540, json!("300"))
            ] }
        })
    }

    #[test]
    fn reads_a_page() {
        let cookie = || format!("{COOKIE}=abc");
        let post = parse_page(&page(0, post()), cookie()).unwrap();
        assert_eq!(post.hit.author.as_deref(), Some("Some One"));
        assert_eq!(post.hit.duration, Some(27.0));
        assert!(post
            .hit
            .page_url
            .ends_with("/@someone/video/6742501081818877190"));
        let link = |want| choose(&post, want).unwrap();
        let (url, headers) = link(Want::Video { max_height: 1080 });
        assert_eq!(url.path(), "/h264-720");
        assert!(headers.contains(&("cookie", cookie())));
        assert_eq!(link(Want::Video { max_height: 540 }).0.path(), "/h264-540");
        assert_eq!(link(Want::Sound).0.path(), "/h264-540");
    }

    #[test]
    fn posts_with_pictures_only_have_music() {
        let mut item = post();
        item["video"] = json!({ "duration": 0 });
        item["imagePost"] = json!({});
        item["music"] = json!({ "playUrl": "https://sf16.tiktokcdn.com/song" });
        let post = parse_page(&page(0, item), String::new()).unwrap();
        assert_eq!(choose(&post, Want::Sound).unwrap().0.path(), "/song");
        let video = choose(&post, Want::Video { max_height: 1080 });
        assert!(matches!(video, Err(SourceError::Unsupported(_))));
    }

    #[test]
    fn understands_refusals() {
        let error = |html: &str| parse_page(html, String::new()).err();
        assert_eq!(error("<html>Please wait"), Some(SourceError::Blocked));
        assert_eq!(error(&page(10216, json!({}))), Some(SourceError::NotFound));
        assert_eq!(error(&page(10204, json!({}))), Some(SourceError::Blocked));
        assert!(matches!(
            error(&page(0, json!({}))),
            Some(SourceError::Changed(_))
        ));
    }

    #[test]
    fn tells_posts_from_people() {
        let post = |link: &str| is_post(&Url::parse(link).unwrap());
        assert!(post(
            "https://www.tiktok.com/@a.b/video/6742501081818877190?lang=en"
        ));
        assert!(post("https://www.tiktok.com/@a/photo/6742501081818877190"));
        assert!(post("https://vm.tiktok.com/ZMabc/") && post("https://www.tiktok.com/t/ZTabc/"));
        assert!(!post("https://www.tiktok.com/@someone"));
        assert!(!post("https://www.tiktok.com/@someone/video/x"));
    }
}
