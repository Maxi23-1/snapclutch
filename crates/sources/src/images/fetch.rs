//! Downloads a picture. Links to pages lead to the picture that the page names as its own, as it does for
//! previews in chats. That covers Imgur, Giphy, Tenor, Pinterest and most others.

use std::time::Duration;

use reqwest::Url;

use crate::net::{has_suffix, parse_public, Headers};
use crate::text::decode_entities;
use crate::{Context, Picture, SourceError};

const MAX_BYTES: u64 = 50 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(90);
/// As browsers ask for the pictures of a page. Without it some sites answer with a page around it.
const ACCEPT: &str = "image/avif,image/webp,image/png,image/*,*/*;q=0.8";

pub(crate) async fn fetch(ctx: &Context, link: &str) -> Result<Picture, SourceError> {
    let work = async {
        let (first, page) = match load_any(ctx, &direct(&parse_public(link)?)).await? {
            Loaded::Picture(picture) => return Ok(picture),
            Loaded::Page(url, html) => (named_picture(&html), url),
        };
        let link = first.ok_or_else(no_picture)?;
        let url = page.join(&link).map_err(|_| no_picture())?;
        match load_any(ctx, &direct(&parse_public(url.as_str())?)).await? {
            Loaded::Picture(picture) => Ok(picture),
            Loaded::Page(..) => Err(no_picture()),
        }
    };
    tokio::time::timeout(TIMEOUT, work)
        .await
        .map_err(|_| SourceError::Timeout)?
}

fn no_picture() -> SourceError {
    SourceError::Unsupported("no picture here".into())
}

enum Loaded {
    Picture(Picture),
    Page(Url, String),
}

/// The first of these addresses that works.
async fn load_any(ctx: &Context, urls: &[Url]) -> Result<Loaded, SourceError> {
    let mut failure = None;
    for url in urls {
        match load(ctx, url).await {
            Err(error @ SourceError::Offline) => return Err(error),
            Err(error) => failure = Some(error),
            loaded => return loaded,
        }
    }
    Err(failure.unwrap_or_else(no_picture))
}

async fn load(ctx: &Context, url: &Url) -> Result<Loaded, SourceError> {
    let headers: Headers = vec![("accept", ACCEPT.to_owned())];
    let answer = ctx.http.open_with(url, &headers).await?;
    let (url, content_type) = (answer.url().clone(), answer.content_type());
    // Videos and archives are not worth the wait.
    let is_promising = content_type.starts_with("image/")
        || content_type.starts_with("text/html")
        || matches!(
            content_type.as_str(),
            "" | "application/octet-stream" | "binary/octet-stream" | "application/xhtml+xml"
        );
    if !is_promising {
        return Err(no_picture());
    }
    let bytes = answer.body(MAX_BYTES).await?;
    match kind_of(&bytes) {
        Some(mime) => Ok(Loaded::Picture(Picture { bytes, mime })),
        None if content_type.contains("html") => {
            let html = String::from_utf8_lossy(&bytes).into_owned();
            Ok(Loaded::Page(url, html))
        }
        None => Err(no_picture()),
    }
}

/// By content, because servers mislabel files. SVG is not among them: it is a program more than a picture.
fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    let at = |offset: usize, magic: &[u8]| {
        let part = bytes.get(offset..offset + magic.len());
        part.is_some_and(|part| part == magic)
    };
    if at(0, b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if at(0, b"\xFF\xD8\xFF") {
        Some("image/jpeg")
    } else if at(0, b"GIF87a") || at(0, b"GIF89a") {
        Some("image/gif")
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        Some("image/webp")
    } else if at(4, b"ftypavif") || at(4, b"ftypavis") {
        Some("image/avif")
    } else if at(0, b"BM") && at(6, &[0; 4]) {
        Some("image/bmp")
    } else {
        None
    }
}

/// Better addresses for the same picture, best first.
fn direct(url: &Url) -> Vec<Url> {
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    let is = |domain: &str| has_suffix(host, domain);
    let parameter = |name: &str| {
        let value = url.query_pairs().find(|(key, _)| key == name)?.1;
        parse_public(&value).ok()
    };
    let without_query = |host: Option<&str>| {
        let mut url = url.clone();
        url.set_query(None);
        host.is_none_or(|host| url.set_host(Some(host)).is_ok())
            .then_some(url)
    };
    let better = if is("preview.redd.it") {
        without_query(Some("i.redd.it"))
    } else if is("reddit.com") {
        parameter("url")
    } else if url.path() == "/imgres" {
        parameter("imgurl")
    } else if is("bing.com") {
        parameter("mediaurl")
    } else if is("i.imgur.com") {
        // Cut for previews, or not at all.
        without_query(None)
    } else if is("i.pinimg.com") {
        // "/736x/ab/cd/name.jpg"
        url.path()[1..].split_once('/').map(|(_, rest)| {
            let mut url = url.clone();
            url.set_path(&format!("/originals/{rest}"));
            url
        })
    } else if is("media.discordapp.net") {
        full_size(url)
    } else {
        None
    };
    let mut urls: Vec<_> = better.into_iter().collect();
    if !urls.contains(url) {
        urls.push(url.clone());
    }
    urls
}

/// Discord makes smaller copies on demand. What is left in the address proves that it may be opened.
fn full_size(url: &Url) -> Option<Url> {
    let kept: Vec<_> = url
        .query_pairs()
        .filter(|(key, _)| !matches!(&**key, "width" | "height" | "format" | "quality"))
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let mut full = url.clone();
    full.query_pairs_mut().clear().extend_pairs(kept);
    Some(full)
}

/// The address in `<meta property="og:image" content="...">`, however the page writes it.
fn named_picture(html: &str) -> Option<String> {
    [
        "og:image",
        "og:image:url",
        "twitter:image",
        "twitter:image:src",
    ]
    .iter()
    .find_map(|name| {
        html.split("<meta").skip(1).find_map(|tag| {
            let tag = &tag[..tag.find('>')?];
            let is_it = ["property", "name"]
                .iter()
                .any(|key| attribute(tag, key) == Some(name));
            let content = attribute(tag, "content").filter(|_| is_it)?.trim();
            (!content.is_empty()).then(|| decode_entities(content))
        })
    })
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let is_whole = rest[..at].ends_with(|c: char| c.is_whitespace());
        rest = &rest[at + name.len()..];
        let Some(value) = rest.strip_prefix('=').filter(|_| is_whole) else {
            continue;
        };
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        return value[1..].split(quote).next();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_pictures_by_their_content() {
        assert_eq!(kind_of(b"\x89PNG\r\n\x1a\n..."), Some("image/png"));
        assert_eq!(kind_of(b"\xFF\xD8\xFF\xE0"), Some("image/jpeg"));
        assert_eq!(kind_of(b"GIF89a"), Some("image/gif"));
        assert_eq!(kind_of(b"RIFF\x01\x02\x03\x04WEBPVP8 "), Some("image/webp"));
        assert_eq!(kind_of(b"\0\0\0\x20ftypavif"), Some("image/avif"));
        assert_eq!(kind_of(b"BM\x36\0\0\0\0\0\0\0"), Some("image/bmp"));
        for other in [
            &b"<svg xmlns="[..],
            b"<html>",
            b"RIFF\0\0\0\0WAVE",
            b"BMW is a car",
            b"",
            b"MZ",
        ] {
            assert_eq!(kind_of(other), None);
        }
    }

    #[test]
    fn finds_the_picture_of_a_page() {
        let picture = |html: &str| named_picture(html);
        let imgur = r#"<meta name="twitter:image" data-x="true" content="https://i.imgur.com/ah.jpg">
            <meta property="og:image:width" content="600"><meta property="og:image" data-react-helmet="true" content="https://i.imgur.com/a.jpeg?fb&amp;x">"#;
        assert_eq!(
            picture(imgur).as_deref(),
            Some("https://i.imgur.com/a.jpeg?fb&x")
        );
        let pinterest = r#"<meta content='https://i.pinimg.com/736x/a.jpg' data-app="true" name="og:image" property="og:image"/>"#;
        assert_eq!(
            picture(pinterest).as_deref(),
            Some("https://i.pinimg.com/736x/a.jpg")
        );
        assert_eq!(
            picture("<meta property=\"og:image\" content=\"\"><meta charset=x>"),
            None
        );
        assert_eq!(picture("<meta"), None);
    }

    #[test]
    fn prefers_the_whole_picture() {
        let first = |link: &str| direct(&Url::parse(link).unwrap())[0].to_string();
        let same = "https://example.com/a.png?width=3";
        assert_eq!(first(same), same);
        assert_eq!(
            first("https://i.imgur.com/a.jpeg?fb"),
            "https://i.imgur.com/a.jpeg"
        );
        assert_eq!(
            first("https://i.pinimg.com/736x/5/a.jpg"),
            "https://i.pinimg.com/originals/5/a.jpg"
        );
        assert_eq!(
            first("https://preview.redd.it/a.jpg?width=640&s=1"),
            "https://i.redd.it/a.jpg"
        );
        let media = "https://www.reddit.com/media?url=https%3A%2F%2Fi.redd.it%2Fa.jpg";
        assert_eq!(first(media), "https://i.redd.it/a.jpg");
        let google = "https://www.google.com/imgres?imgurl=https%3A%2F%2Fa.com%2Fb.png&w=1";
        assert_eq!(first(google), "https://a.com/b.png");
        let discord = "https://media.discordapp.net/attachments/1/2/a.png?ex=1&is=2&hm=3&width=40&format=webp";
        assert_eq!(
            first(discord),
            "https://media.discordapp.net/attachments/1/2/a.png?ex=1&is=2&hm=3"
        );
        // An address inside another one is no way around the protection.
        let inside = "https://www.google.com/imgres?imgurl=https%3A%2F%2F127.0.0.1%2Fb.png";
        assert_eq!(first(inside), inside);
        assert_eq!(
            direct(&Url::parse("https://i.pinimg.com/736x/5/a.jpg").unwrap()).len(),
            2
        );
    }
}
