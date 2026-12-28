//! The `snap` protocol: bytes that the page loads by address. `ui/src/lib/api.ts` lists the addresses.
//!
//! An address only ever names an id that the library or the editor knows, never a path, so nothing else
//! on the computer can be reached through it.

mod range;

use crate::{
    app::{self, App},
    error::{AppError, Kind, Result},
    util::is_safe_id,
};
use range::Slice;
use std::{
    borrow::Cow,
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use tauri::{
    http::{header, Request, Response, StatusCode},
    Builder, Wry,
};

pub const NAME: &str = "snap";
/// Pages that may read the bytes, for example to draw a video with WebGL. The last one is the
/// development server.
const PAGES: [&str; 4] = [
    "http://tauri.localhost",
    "https://tauri.localhost",
    "tauri://localhost",
    "http://localhost:5190",
];
/// Pictures under an address never change.
const KEEP: &str = "private, max-age=604800";
const NO_KEEP: &str = "no-cache";

pub fn register(builder: Builder<Wry>) -> Builder<Wry> {
    builder.register_asynchronous_uri_scheme_protocol(NAME, |context, request, responder| {
        let handle = context.app_handle().clone();
        // Files are read and pictures are made here, which must not hold up the window.
        tauri::async_runtime::spawn_blocking(move || {
            responder.respond(app::with(&handle, |app| answer(app, &request)));
        });
    })
}

struct Reply {
    status: StatusCode,
    kind: &'static str,
    keep: &'static str,
    /// The part of the whole that `body` is.
    slice: Option<Slice>,
    body: Vec<u8>,
}

impl Reply {
    fn picture(kind: &'static str, body: Vec<u8>) -> Self {
        Self {
            status: StatusCode::OK,
            kind,
            keep: KEEP,
            slice: None,
            body,
        }
    }
}

fn answer(app: &App, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let origin = request.headers().get(header::ORIGIN);
    let origin = origin.and_then(|origin| origin.to_str().ok());
    let origin = origin.filter(|origin| PAGES.contains(origin));
    let mut response = Response::builder().header(header::VARY, "Origin");
    if let Some(origin) = origin {
        response = response
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin)
            .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "Range")
            .header(
                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                "Content-Range, Content-Length",
            );
    }
    let response = match find(app, request) {
        Ok(reply) => {
            let mut response = response
                .status(reply.status)
                .header(header::CONTENT_TYPE, reply.kind)
                .header(header::CACHE_CONTROL, reply.keep)
                .header(header::CONTENT_LENGTH, reply.body.len());
            if let Some(slice) = reply.slice {
                response = response.header(header::ACCEPT_RANGES, "bytes");
                if reply.status == StatusCode::PARTIAL_CONTENT {
                    response = response.header(header::CONTENT_RANGE, slice.header());
                }
            }
            response.body(Cow::Owned(reply.body))
        }
        Err(error) => {
            let status = match error.kind {
                Kind::NotFound => StatusCode::NOT_FOUND,
                Kind::NeedsTools => StatusCode::SERVICE_UNAVAILABLE,
                Kind::Unsupported => StatusCode::UNPROCESSABLE_ENTITY,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            // A thumbnail that cannot be made yet can be made later.
            response
                .status(status)
                .header(header::CACHE_CONTROL, "no-store")
                .body(Cow::Owned(serde_json::to_vec(&error).unwrap_or_default()))
        }
    };
    response.expect("the headers are valid")
}

/// The parts of an address, checked.
#[derive(Debug, PartialEq)]
struct Address<'a> {
    kind: &'a str,
    id: &'a str,
    /// Of the library, where the kind takes clips and media.
    is_clip: bool,
    /// Place of a sound in its file.
    stream: Option<u32>,
    query: HashMap<&'a str, &'a str>,
}

impl<'a> Address<'a> {
    fn parse(path: &'a str, query: Option<&'a str>) -> Option<Self> {
        let (kind, rest) = path.trim_start_matches('/').split_once('/')?;
        let (is_clip, rest) = match rest.strip_prefix("clip:").or(rest.strip_prefix("clip%3A")) {
            Some(rest) => (true, rest),
            None => {
                let media = rest
                    .strip_prefix("media:")
                    .or(rest.strip_prefix("media%3A"));
                (kind.starts_with("clip"), media.unwrap_or(rest))
            }
        };
        let (id, stream) = match rest.rsplit_once('.') {
            Some((id, stream)) => (id, Some(stream.parse().ok()?)),
            None => (rest, None),
        };
        let query = query.unwrap_or_default().split('&');
        is_safe_id(id).then(|| Self {
            kind,
            id,
            is_clip,
            stream,
            query: query.filter_map(|pair| pair.split_once('=')).collect(),
        })
    }

    fn number<T: std::str::FromStr>(&self, name: &str) -> Option<T> {
        self.query.get(name)?.parse().ok()
    }
}

fn find(app: &App, request: &Request<Vec<u8>>) -> Result<Reply> {
    let uri = request.uri();
    let address = Address::parse(uri.path(), uri.query()).ok_or_else(AppError::not_found)?;
    let wanted = request.headers().get(header::RANGE);
    let wanted = wanted.and_then(|range| range.to_str().ok());
    let id = address.id;
    match address.kind {
        "clip" => file(&app.clip(id)?.path, wanted),
        "clip-thumb" => Ok(image(app.clip_thumbnail(id)?)),
        "media" => file(&app.media_file(id)?, wanted),
        "temporary" => file(&app.fetched_file(id)?, wanted),
        "picture" => file(&app.fetched_picture(id)?, wanted),
        "original" => file(&app.original_file(id)?, wanted),
        "strip" => {
            let count = address.number("count").unwrap_or(10);
            let height = address.number("height").unwrap_or(60);
            Ok(image(if address.is_clip {
                app.clip_strip(id, count, height)?
            } else {
                app.media_strip(id, count, height)?
            }))
        }
        "clip-sound" => file(&app.clip_sound(id, address.stream.unwrap_or(0))?, wanted),
        "wave" => {
            let stream = address.stream.unwrap_or(0);
            let from = address
                .number("from")
                .filter(|from: &f64| from.is_finite())
                .unwrap_or(0.0);
            let to = address.number("to").filter(|to: &f64| to.is_finite());
            let count = address.number("count").unwrap_or(500).clamp(1, 16_384);
            let peaks = if address.is_clip {
                app.clip_wave(id, stream, (from, to), count)?
            } else {
                app.media_wave(id, stream, (from, to), count)?
            };
            Ok(Reply {
                keep: NO_KEEP,
                ..Reply::picture(
                    "application/octet-stream",
                    peaks.into_iter().flat_map(i16::to_le_bytes).collect(),
                )
            })
        }
        "icon" => Ok(image(app.game_icon(id)?)),
        _ => Err(AppError::not_found()),
    }
}

fn image(body: Vec<u8>) -> Reply {
    let kind = if body.starts_with(b"\x89PNG") {
        "image/png"
    } else {
        "image/jpeg"
    };
    Reply::picture(kind, body)
}

fn status(wanted: Option<&str>) -> StatusCode {
    if wanted.is_some() {
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    }
}

fn slice(wanted: Option<&str>, size: u64) -> Result<Slice> {
    Slice::of(wanted, size).ok_or_else(|| AppError::unsupported("this range"))
}

fn file(path: &Path, wanted: Option<&str>) -> Result<Reply> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let slice = slice(wanted, size)?;
    let mut body = vec![0; slice.length() as usize];
    file.seek(SeekFrom::Start(slice.from))?;
    file.read_exact(&mut body)?;
    Ok(Reply {
        status: status(wanted),
        kind: kind_of(path),
        keep: NO_KEEP,
        slice: Some(slice),
        body,
    })
}

fn kind_of(path: &Path) -> &'static str {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    match extension.to_lowercase().as_str() {
        "mp4" | "m4v" | "mov" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "ogg" | "opus" | "oga" => "audio/ogg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;

    #[test]
    fn addresses_name_ids_and_nothing_else() {
        let id = |path| Address::parse(path, None).map(|address| address.id);
        assert_eq!(id("/clip/abc123"), Some("abc123"));
        for bad in [
            "/clip/../settings",
            "/clip/..%2F..%2Fsettings.json",
            "/clip/C:/Windows/win.ini",
            "/clip/a/b",
            "/clip/",
            "/clip",
            "/",
            "",
            "/clip/a.b",
            "/wave/clip:../x.0",
        ] {
            assert_eq!(id(bad), None, "{bad}");
        }
    }

    #[test]
    fn sounds_and_sizes_are_read() {
        let wave = Address::parse("/wave/m1.2", Some("from=1.5&to=3&count=200&x")).unwrap();
        assert_eq!((wave.id, wave.stream, wave.is_clip), ("m1", Some(2), false));
        assert_eq!(wave.number("from"), Some(1.5));
        assert_eq!(wave.number::<u32>("missing"), None);
        let clip = Address::parse("/wave/clip:abc.0", None).unwrap();
        assert!(clip.is_clip && clip.id == "abc");
        assert!(Address::parse("/strip/clip%3Aabc", None).unwrap().is_clip);
        assert!(!Address::parse("/strip/media:abc", None).unwrap().is_clip);
        assert!(Address::parse("/clip-sound/abc.1", None).unwrap().is_clip);
    }

    #[test]
    fn files_are_sent_in_parts() {
        let folder = TestFolder::new();
        let path = folder.0.join("a.mp4");
        std::fs::write(&path, [1, 2, 3, 4, 5]).unwrap();
        let part = file(&path, Some("bytes=1-2")).unwrap();
        assert_eq!(
            (part.status, part.body.as_slice()),
            (StatusCode::PARTIAL_CONTENT, &[2, 3][..])
        );
        assert_eq!(part.slice.unwrap().header(), "bytes 1-2/5");
        assert_eq!(file(&path, None).unwrap().body.len(), 5);
        assert!(file(&path, Some("bytes=9-")).is_err());
        assert!(file(&folder.0.join("none.mp4"), None).is_err());
    }
}
