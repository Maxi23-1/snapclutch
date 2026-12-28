//! Where pictures are looked for. All of them answer without an account or a key.
//!
//! Only Openverse and Wikimedia Commons know under which license a picture is. For the others it stays
//! empty, which means that it most likely belongs to somebody.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::Url;
use serde_json::Value;

use super::{Answer, Found};
use crate::net::parse_public;
use crate::sites::{list_at, text_at, with_query};
use crate::text::{between, decode_entities, plain, words};
use crate::{Context, ImageHit, SourceError};

/// The most used templates for memes. They hardly change, and the list is the same for every search.
#[derive(Default)]
pub(crate) struct Templates(Mutex<Option<Arc<Vec<ImageHit>>>>);

fn changed(name: &str) -> SourceError {
    SourceError::Changed(name.into())
}

fn size(value: &Value) -> u32 {
    value.as_u64().unwrap_or(0) as u32
}

fn nothing() -> Found {
    Found {
        hits: Vec::new(),
        more: false,
    }
}

/// `transparent` asks for pictures without a background, which are stickers and logos.
pub(super) async fn bing(ctx: &Context, query: &str, page: u32, transparent: bool) -> Answer {
    const COUNT: u32 = 35;
    let first = ((page - 1) * COUNT + 1).to_string();
    let count = COUNT.to_string();
    let mut parameters = vec![
        ("q", query),
        ("first", &first),
        ("count", &count),
        ("adlt", "moderate"),
    ];
    if transparent {
        parameters.push(("qft", "+filterui:photo-transparent"));
    }
    let url = with_query("https://www.bing.com/images/async", &parameters);
    let html = ctx.http.text(&url).await?;
    let hits = parse_bing(&html);
    if hits.is_empty() && !html.contains("id=\"mmComponent_images") && html.contains("captcha") {
        return Err(SourceError::Blocked);
    }
    Ok(Found {
        more: !hits.is_empty(),
        hits,
    })
}

fn parse_bing(html: &str) -> Vec<ImageHit> {
    html.split("class=\"iusc\"")
        .skip(1)
        .filter_map(|block| {
            let about = decode_entities(between(block, " m=\"", "\"")?);
            let about: Value = serde_json::from_str(&about).ok()?;
            let link = decode_entities(between(block, "href=\"", "\"")?);
            let link = Url::parse("https://www.bing.com").ok()?.join(&link).ok()?;
            let number = |name: &str| {
                let value = link.query_pairs().find(|(key, _)| key == name)?.1;
                value.parse::<u32>().ok()
            };
            // Bing puts marks for its own bold letters around the words of the search.
            let is_mark = |c: char| ('\u{E000}'..='\u{F8FF}').contains(&c);
            let title = text_at(&about, "/t")?.replace(is_mark, "");
            Some(ImageHit {
                source: "Bing".into(),
                id: text_at(&about, "/mid")?,
                title,
                author: None,
                license: None,
                page_url: text_at(&about, "/purl")?,
                thumbnail: text_at(&about, "/turl")?,
                url: parse_public(&text_at(&about, "/murl")?).ok()?.into(),
                width: number("expw")?,
                height: number("exph")?,
            })
        })
        .collect()
}

pub(super) async fn imgflip(ctx: &Context, query: &str, page: u32) -> Answer {
    if page > 1 {
        return Ok(nothing());
    }
    let lock = || ctx.templates.0.lock().unwrap_or_else(|e| e.into_inner());
    let known = lock().clone();
    let templates = match known {
        Some(templates) => templates,
        None => {
            let url = parse_public("https://api.imgflip.com/get_memes")?;
            let templates = parse_imgflip(&ctx.http.json(&url).await?);
            let templates = Arc::new(templates.ok_or_else(|| changed("Imgflip"))?);
            *lock() = Some(templates.clone());
            templates
        }
    };
    let wanted = words(query);
    let is_wanted = |hit: &&ImageHit| is_like(&wanted, &hit.title);
    Ok(Found {
        hits: templates.iter().filter(is_wanted).cloned().collect(),
        more: false,
    })
}

/// Every word of the search is in the title. "Meme" and the like go without saying.
fn is_like(wanted: &[String], title: &str) -> bool {
    const OBVIOUS: [&str; 5] = ["meme", "memes", "template", "templates", "png"];
    let title = words(title);
    let mut wanted = wanted
        .iter()
        .filter(|word| !OBVIOUS.contains(&word.as_str()))
        .peekable();
    // A search for just "memes" gets them all.
    wanted.all(|word| title.contains(word))
}

fn parse_imgflip(answer: &Value) -> Option<Vec<ImageHit>> {
    let memes = answer.pointer("/data/memes")?.as_array()?;
    let hits = memes.iter().filter_map(|meme| {
        let id = text_at(meme, "/id")?;
        let url = text_at(meme, "/url")?;
        Some(ImageHit {
            source: "Imgflip".into(),
            title: text_at(meme, "/name")?,
            author: None,
            license: None,
            page_url: format!("https://imgflip.com/memetemplate/{id}"),
            // Small versions are in a folder of their own.
            thumbnail: url.replacen("i.imgflip.com/", "i.imgflip.com/4/", 1),
            url,
            width: size(&meme["width"]),
            height: size(&meme["height"]),
            id,
        })
    });
    Some(hits.collect())
}

/// Stickers have a transparent background and are at most 498 pixels wide.
pub(super) async fn tenor(ctx: &Context, query: &str, page: u32) -> Answer {
    /// It always has plenty, and they would fill the end of every page.
    const MOST: usize = 25;
    // The page only carries the start of the list.
    if page > 1 {
        return Ok(nothing());
    }
    let mut url = with_query("https://tenor.com/search/", &[]);
    let name = format!("{}-stickers", words(query).join("-"));
    if let Ok(mut parts) = url.path_segments_mut() {
        parts.pop_if_empty().push(&name);
    }
    let hits = parse_tenor(&ctx.http.text(&url).await?);
    let mut hits = hits.ok_or_else(|| changed("Tenor"))?;
    hits.truncate(MOST);
    Ok(Found { hits, more: false })
}

fn parse_tenor(html: &str) -> Option<Vec<ImageHit>> {
    let data = &html[html.find("id=\"store-cache\"")?..];
    let data: Value = serde_json::from_str(between(data, ">", "</script>")?).ok()?;
    let searches = data.pointer("/universal/search")?.as_object()?;
    let stickers = searches.values().flat_map(|it| list_at(it, "/results"));
    let hits = stickers.filter_map(|sticker| {
        let files = &sticker["media_formats"];
        let file = &files["webp_transparent"];
        let is_sticker = list_at(sticker, "/flags").iter().any(|it| it == "sticker");
        if !is_sticker {
            return None;
        }
        Some(ImageHit {
            source: "Tenor".into(),
            id: text_at(sticker, "/id")?,
            title: text_at(sticker, "/h1_title")?,
            author: text_at(sticker, "/user/username"),
            license: None,
            page_url: text_at(sticker, "/itemurl")?,
            thumbnail: text_at(files, "/tinywebp_transparent/url")?,
            url: text_at(file, "/url")?,
            width: size(&file["dims"][0]),
            height: size(&file["dims"][1]),
        })
    });
    Some(hits.collect())
}

/// Strangers get 200 answers a day with 20 pictures each, and at most 12 pages.
pub(super) async fn openverse(ctx: &Context, query: &str, page: u32) -> Answer {
    const LAST_PAGE: u32 = 12;
    if page > LAST_PAGE {
        return Ok(nothing());
    }
    let number = page.to_string();
    let parameters = [("q", query), ("page", &number), ("page_size", "20")];
    let url = with_query("https://api.openverse.org/v1/images/", &parameters);
    let answer = ctx.http.json(&url).await?;
    let hits = parse_openverse(&answer).ok_or_else(|| changed("Openverse"))?;
    let pages = size(&answer["page_count"]).min(LAST_PAGE);
    Ok(Found {
        hits,
        more: page < pages,
    })
}

fn parse_openverse(answer: &Value) -> Option<Vec<ImageHit>> {
    let pictures = answer["results"].as_array()?;
    let hits = pictures.iter().filter_map(|picture| {
        let version = text_at(picture, "/license_version").unwrap_or_default();
        let is_drawing = text_at(picture, "/filetype").as_deref() == Some("svg");
        let url = text_at(picture, "/url")?;
        if is_drawing || url.ends_with(".svg") {
            return None;
        }
        Some(ImageHit {
            source: "Openverse".into(),
            id: text_at(picture, "/id")?,
            title: text_at(picture, "/title").unwrap_or_else(|| "Openverse".into()),
            author: text_at(picture, "/creator"),
            license: Some(license(&text_at(picture, "/license")?, &version)),
            page_url: text_at(picture, "/foreign_landing_url")?,
            thumbnail: text_at(picture, "/thumbnail")?,
            url,
            width: size(&picture["width"]),
            height: size(&picture["height"]),
        })
    });
    Some(hits.collect())
}

/// "CC BY-SA 4.0" from "by-sa" and "4.0".
fn license(code: &str, version: &str) -> String {
    match code {
        "pdm" => "Public domain".into(),
        "cc0" => "CC0".into(),
        code => format!("CC {} {version}", code.to_uppercase())
            .trim()
            .to_owned(),
    }
}

pub(super) async fn commons(ctx: &Context, query: &str, page: u32) -> Answer {
    const COUNT: u32 = 20;
    const ATTEMPTS: u32 = 2;
    let offset = ((page - 1) * COUNT).to_string();
    let search = format!("{query} -filemime:pdf -filemime:djvu");
    let count = COUNT.to_string();
    let url = with_query(
        "https://commons.wikimedia.org/w/api.php",
        &[
            ("action", "query"),
            ("format", "json"),
            ("formatversion", "2"),
            ("generator", "search"),
            ("gsrsearch", &search),
            ("gsrnamespace", "6"),
            ("gsrlimit", &count),
            ("gsroffset", &offset),
            ("prop", "imageinfo"),
            ("iiprop", "url|size|mime|extmetadata"),
            ("iiextmetadatafilter", "LicenseShortName|Artist"),
            ("iiurlwidth", "400"),
        ],
    );
    let mut answer = ctx.http.json(&url).await?;
    // Now and then its search is too busy for a moment.
    for _ in 1..ATTEMPTS {
        if answer.get("error").is_some() {
            tokio::time::sleep(Duration::from_millis(400)).await;
            answer = ctx.http.json(&url).await?;
        }
    }
    if answer.get("error").is_some() {
        return Err(SourceError::Blocked);
    }
    Ok(Found {
        hits: parse_commons(&answer),
        more: answer.get("continue").is_some(),
    })
}

fn parse_commons(answer: &Value) -> Vec<ImageHit> {
    // They come sorted by number.
    let mut pages: Vec<_> = list_at(answer, "/query/pages").iter().collect();
    pages.sort_by_key(|page| page["index"].as_u64());
    pages.into_iter().filter_map(parse_commons_file).collect()
}

fn parse_commons_file(page: &Value) -> Option<ImageHit> {
    /// Drawings are taken as a picture of this width.
    const DRAWN: f64 = 960.0;
    let file = page.pointer("/imageinfo/0")?;
    let (mut width, mut height) = (size(&file["width"]), size(&file["height"]));
    let url = match file["mime"].as_str()? {
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" => text_at(file, "/url")?,
        "image/svg+xml" => {
            height = (DRAWN * f64::from(height) / f64::from(width.max(1))).round() as u32;
            width = DRAWN as u32;
            text_at(file, "/responsiveUrls/2").filter(|url| url.contains("/960px-"))?
        }
        _ => return None,
    };
    let about = |key: &str| {
        let text = text_at(file, &format!("/extmetadata/{key}/value"))?;
        let text = plain(&text);
        (!text.is_empty()).then_some(text)
    };
    let title = text_at(page, "/title")?;
    let title = title.strip_prefix("File:").unwrap_or(&title);
    Some(ImageHit {
        source: "Wikimedia Commons".into(),
        id: page["pageid"].as_u64()?.to_string(),
        title: crate::text::without_extension(title).to_owned(),
        author: about("Artist"),
        license: about("LicenseShortName"),
        page_url: text_at(file, "/descriptionurl")?,
        thumbnail: text_at(file, "/thumburl")?,
        url,
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_bing() {
        let html = r#"<li><a class="iusc" m="{&quot;purl&quot;:&quot;https://a.com/page&quot;,&quot;murl&quot;:&quot;http://a.com/x.png?a=1&amp;b=2&quot;,&quot;turl&quot;:&quot;https://ts2.mm.bing.net/th?id=1&quot;,&quot;t&quot;:&quot;A Creeper&quot;,&quot;mid&quot;:&quot;C6&quot;}" href="/images/search?view=detailV2&amp;exph=1059&amp;expw=626"></a>
            <a class="iusc" m="{}" href="/x"></a>
            <a class="iusc" m="{&quot;purl&quot;:&quot;https://a.com&quot;,&quot;murl&quot;:&quot;https://192.168.1.1/x.png&quot;,&quot;turl&quot;:&quot;https://b&quot;,&quot;t&quot;:&quot;A&quot;,&quot;mid&quot;:&quot;1&quot;}" href="/i?exph=1&amp;expw=1"></a>"#;
        let hits = parse_bing(html);
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].width, hits[0].height), (626, 1059));
        assert_eq!(hits[0].url, "https://a.com/x.png?a=1&b=2");
        assert_eq!(hits[0].license, None);
    }

    #[test]
    fn finds_templates_by_name() {
        let answer = json!({ "data": { "memes": [{ "id": "1", "name": "Drake Hotline Bling",
            "url": "https://i.imgflip.com/30b1gx.jpg", "width": 1200, "height": 1100 }] } });
        let hits = parse_imgflip(&answer).unwrap();
        assert_eq!(hits[0].thumbnail, "https://i.imgflip.com/4/30b1gx.jpg");
        assert_eq!(hits[0].height, 1100);
        let like = |query: &str| is_like(&words(query), &hits[0].title);
        assert!(like("drake") && like("Drake meme") && like("memes"));
        assert!(!like("drake album") && !like("doge"));
        assert!(parse_imgflip(&json!({})).is_none());
    }

    #[test]
    fn reads_stickers() {
        let file = |name: &str| json!({ "url": format!("https://media.tenor.com/{name}"), "dims": [498, 300] });
        let sticker = |flags: Value| {
            json!({ "id": "7", "h1_title": "Cat Sticker", "flags": flags, "itemurl": "https://tenor.com/view/7",
                    "user": { "username": "someone" }, "media_formats": {
                        "webp_transparent": file("large"), "tinywebp_transparent": file("small") } })
        };
        let results = json!([sticker(json!(["sticker"])), sticker(json!([]))]);
        let data = json!({ "universal": { "search": { "cat-stickers": { "results": results } } } });
        let html = format!("<script id=\"store-cache\" type=\"text/x-cache\">{data}</script>");
        let hits = parse_tenor(&html).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].width, hits[0].height), (498, 300));
        assert!(hits[0].url.ends_with("large") && hits[0].thumbnail.ends_with("small"));
        assert!(parse_tenor("<html>").is_none());
    }

    #[test]
    fn reads_openverse() {
        let answer = json!({ "results": [
            { "id": "a", "title": "Ship", "creator": "Jim", "license": "by-nc", "license_version": "2.0",
              "foreign_landing_url": "https://flickr.com/1", "thumbnail": "https://t", "url": "https://u/a.jpg",
              "width": 1024, "height": 559 },
            { "id": "b", "license": "by", "foreign_landing_url": "https://x", "thumbnail": "https://t",
              "url": "https://u/b.svg" }
        ] });
        let hits = parse_openverse(&answer).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].license.as_deref(), Some("CC BY-NC 2.0"));
        assert_eq!(license("cc0", "1.0"), "CC0");
        assert_eq!(license("pdm", "1.0"), "Public domain");
    }

    #[test]
    fn reads_commons() {
        let page = |id: u64, index: u64, mime: &str| {
            json!({ "pageid": id, "index": index, "title": "File:Red pad.v2.png", "imageinfo": [{
                "mime": mime, "width": 200, "height": 100, "url": "https://upload/original",
                "thumburl": "https://thumb/500px-x", "descriptionurl": "https://commons/File:x",
                "responsiveUrls": { "2": "https://thumb/960px-x.png" },
                "extmetadata": { "Artist": { "value": "<a href=\"//x\">Eve &amp; Co</a>" },
                                 "LicenseShortName": { "value": "CC BY-SA 4.0" } } }] })
        };
        let pages = json!([
            page(1, 3, "image/svg+xml"),
            page(2, 1, "image/png"),
            page(3, 2, "audio/ogg")
        ]);
        let hits = parse_commons(&json!({ "query": { "pages": pages } }));
        let ids: Vec<_> = hits.iter().map(|hit| hit.id.as_str()).collect();
        assert_eq!(ids, ["2", "1"]);
        assert_eq!(hits[0].title, "Red pad.v2");
        assert_eq!(hits[0].author.as_deref(), Some("Eve & Co"));
        assert_eq!(hits[0].license.as_deref(), Some("CC BY-SA 4.0"));
        assert_eq!((hits[1].width, hits[1].height), (960, 480));
        assert!(hits[1].url.contains("960px"));
        assert!(parse_commons(&json!({ "batchcomplete": true })).is_empty());
    }
}
