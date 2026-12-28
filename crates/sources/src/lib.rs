//! Searches sites for sounds and videos, downloads them and resolves pasted links. Everything here
//! is I/O; decoding happens elsewhere.

mod error;
mod files;
mod formats;
mod images;
mod matching;
mod model;
mod net;
mod process;
mod quality;
mod sites;
#[cfg(test)]
mod test_support;
mod text;
mod tools;
mod ytdlp;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use error::SourceError;
pub use model::*;

use reqwest::Url;

use files::{Room, Staging};
use net::{parse_public, Cache, Headers};
use quality::MAX_VIDEO_BYTES;
use sites::{youtube, Context, Pieces, Place};
use tools::Tools;
use ytdlp::{Shares, MAX_AUDIO_BYTES};

const SOUND_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const VIDEO_TIMEOUT: Duration = Duration::from_secs(3 * 60 * 60);
/// Three out of four work, so this many in a row means that something else is wrong.
const MAX_VISITORS: usize = 6;
const MAX_QUERY_CHARS: usize = 200;
const MAX_PAGE: u32 = 50;

/// Every source but [`SourceId::Link`], in the order worth showing them. Not all can be searched.
pub fn sources() -> Vec<SourceInfo> {
    sites::all().map(|site| site.info()).collect()
}

/// Entry point for everything that needs the network. Cheap to clone.
#[derive(Clone)]
pub struct Sources {
    shared: Arc<Shared>,
}

struct Shared {
    context: Context,
    pages: Cache<PageKey, SearchPage>,
    images: Cache<(String, u32), ImagePage>,
}

type Progress<'a> = &'a (dyn Fn(f32) + Send + Sync);
/// What was downloaded, and the sound of a video if it is apart.
type Files = (PathBuf, Option<PathBuf>);

/// Asking in another way would end the same.
fn is_hopeless(error: &SourceError) -> bool {
    use SourceError::*;
    matches!(error, Offline | Unsupported(_) | DiskFull | Io(_))
}

/// `None` as the query stands for the trending list.
type PageKey = (SourceId, Option<String>, u32);

impl Sources {
    /// yt-dlp and its JavaScript runtime live in `data_dir/tools`, and so does FFmpeg.
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            shared: Arc::new(Shared {
                context: Context::new(Tools::new(data_dir.join("tools"))),
                pages: Cache::new(100, Duration::from_secs(600)),
                images: Cache::new(50, Duration::from_secs(600)),
            }),
        }
    }

    /// Pages start at 1.
    pub async fn search(
        &self,
        source: SourceId,
        query: &str,
        page: u32,
    ) -> Result<SearchPage, SourceError> {
        let query = clean_query(query);
        if query.is_empty() {
            return Ok(SearchPage::default());
        }
        self.page(source, Some(query), page).await
    }

    pub async fn trending(&self, source: SourceId, page: u32) -> Result<SearchPage, SourceError> {
        self.page(source, None, page).await
    }

    async fn page(
        &self,
        source: SourceId,
        query: Option<String>,
        page: u32,
    ) -> Result<SearchPage, SourceError> {
        let site = sites::site(source)
            .ok_or_else(|| SourceError::Unsupported("searching links".into()))?;
        let page = page.max(1);
        if page > MAX_PAGE {
            return Ok(SearchPage::default());
        }
        let key = (source, query, page);
        if let Some(known) = self.shared.pages.get(&key) {
            return Ok(known);
        }
        let context = &self.shared.context;
        let found = match &key.1 {
            Some(query) => site.search(context, query, page).await?,
            None => site.trending(context, page).await?,
        };
        if !found.hits.is_empty() {
            self.shared.pages.put(key, found.clone());
        }
        Ok(found)
    }

    /// Downloads the sound or the video of `hit` into `dir`, which is created if missing, under a safe
    /// name that is not taken. A sound is playable without conversion. A video may come in two files,
    /// see [`Fetched::sound`].
    ///
    /// Dropping the future ends the download and leaves nothing behind.
    pub async fn fetch(
        &self,
        hit: &Hit,
        dir: &Path,
        want: Want,
        progress: impl Fn(f32) + Send + Sync,
    ) -> Result<Fetched, SourceError> {
        let furthest = Mutex::new(0.0_f32);
        // A second attempt starts over, but a bar that jumps back looks broken.
        let progress = |fraction: f32| {
            let mut furthest = furthest.lock().unwrap_or_else(|e| e.into_inner());
            if fraction > *furthest {
                *furthest = fraction;
                progress(fraction);
            }
        };
        let timeout = match want {
            Want::Sound => SOUND_TIMEOUT,
            Want::Video { .. } => VIDEO_TIMEOUT,
        };
        let download = self.download(hit, dir, want, &progress);
        let (path, sound) = tokio::time::timeout(timeout, download)
            .await
            .map_err(|_| SourceError::Timeout)??;
        progress(1.0);
        Ok(Fetched {
            path,
            sound,
            hit: hit.clone(),
        })
    }

    async fn download(
        &self,
        hit: &Hit,
        dir: &Path,
        want: Want,
        progress: Progress<'_>,
    ) -> Result<Files, SourceError> {
        let context = &self.shared.context;
        let mut place = sites::locate(context, hit, want).await?;
        let staging = Staging::new(dir)?;
        let mut visitors = 0;
        let (file, sound) = loop {
            let (page, because) = match place {
                Place::Http { url, headers, page } => {
                    let file = staging.folder().join("direct");
                    match (self.save(&url, &headers, &file, want, progress).await, page) {
                        (Ok(()), _) => break (file, None),
                        (Err(error), Some(page)) if !is_hopeless(&error) => (page, Some(error)),
                        (Err(error), _) => return Err(error),
                    }
                }
                Place::Pieces {
                    file,
                    sound,
                    page,
                    visitor,
                } => {
                    let saved = self.save_pieces(&file, sound.as_ref(), staging.folder(), progress);
                    match (saved.await, visitor) {
                        (Ok(files), _) => break files,
                        (Err(error), _) if is_hopeless(&error) => return Err(error),
                        (Err(SourceError::Blocked), Some(visitor)) if visitors < MAX_VISITORS => {
                            visitors += 1;
                            place =
                                youtube::place_for_another(context, &page, &visitor, want).await?;
                            continue;
                        }
                        (Err(error), _) => (page, Some(error)),
                    }
                }
                Place::YtDlp { page, because } => (page, because),
            };
            break self
                .with_ytdlp(&page, because, staging.folder(), want, progress)
                .await?;
        };
        if want == Want::Sound {
            return Ok((staging.publish(&file, &hit.title)?, None));
        }
        let path = staging.publish_video(&file, &hit.title)?;
        let sound = sound.map(|sound| staging.publish(&sound, &hit.title));
        match sound.transpose() {
            Ok(sound) => Ok((path, sound)),
            Err(error) => {
                let _ = std::fs::remove_file(path);
                Err(error)
            }
        }
    }

    async fn save(
        &self,
        url: &Url,
        headers: &Headers,
        file: &Path,
        want: Want,
        progress: Progress<'_>,
    ) -> Result<(), SourceError> {
        let limit = match want {
            Want::Sound => MAX_AUDIO_BYTES,
            Want::Video { .. } => MAX_VIDEO_BYTES,
        };
        let answer = self.shared.context.http.open_with(url, headers).await?;
        answer.save(file, limit, progress).await.map(drop)
    }

    async fn save_pieces(
        &self,
        file: &Pieces,
        sound: Option<&Pieces>,
        folder: &Path,
        progress: Progress<'_>,
    ) -> Result<Files, SourceError> {
        let http = &self.shared.context.http;
        let path = folder.join("direct");
        // Whoever chose the files made sure that they are not too large.
        let limit = |file: &Pieces| match file.bytes {
            0 => MAX_AUDIO_BYTES,
            bytes => bytes,
        };
        let Some(sound) = sound else {
            Room::new(&path, file.bytes)?;
            http.save_pieces(&file.urls, &path, limit(file), progress)
                .await?;
            return Ok((path, None));
        };
        Room::new(&path, file.bytes + sound.bytes)?;
        let sound_path = folder.join("direct-sound");
        let shares = Shares::new([file.bytes, sound.bytes], progress);
        let (of_file, of_sound) = (|part| shares.set(0, part), |part| shares.set(1, part));
        tokio::try_join!(
            http.save_pieces(&file.urls, &path, limit(file), &of_file),
            http.save_pieces(&sound.urls, &sound_path, limit(sound), &of_sound),
        )?;
        Ok((path, Some(sound_path)))
    }

    async fn with_ytdlp(
        &self,
        page: &Url,
        because: Option<SourceError>,
        folder: &Path,
        want: Want,
        progress: Progress<'_>,
    ) -> Result<Files, SourceError> {
        let ytdlp = &self.shared.context.ytdlp;
        let files = match want {
            Want::Sound => {
                let sound = ytdlp.download(page, folder, progress).await;
                sound.map(|file| (file, None))
            }
            Want::Video { max_height } => {
                let video = ytdlp.download_video(page, max_height, folder, progress);
                video.await
            }
        };
        files.map_err(|error| match because {
            // The site itself knows best what is wrong with one of its sounds.
            Some(reason @ (SourceError::NotFound | SourceError::Unsupported(_))) => reason,
            _ => error,
        })
    }

    /// Reads any pasted link: a sound, a video, a playlist, an album or an audio file.
    /// `progress` gets the number of tracks found so far.
    pub async fn resolve(
        &self,
        url: &str,
        progress: impl Fn(usize) + Send + Sync,
    ) -> Result<LinkImport, SourceError> {
        let url = parse_public(url)?;
        sites::read_link(&self.shared.context, &url, &progress).await
    }

    /// Best audio matches for a track known only by name, best first.
    pub async fn match_track(&self, track: &ImportTrack) -> Result<Vec<Match>, SourceError> {
        sites::find_song(&self.shared.context, track).await
    }

    /// The same on another site, for when YouTube refuses.
    pub async fn match_track_on(
        &self,
        source: SourceId,
        track: &ImportTrack,
    ) -> Result<Vec<Match>, SourceError> {
        let query = matching::search_query(track);
        let found = self.search(source, &query, 1).await?;
        Ok(matching::rank(track, found.hits))
    }

    pub async fn tools_status(&self) -> ToolsStatus {
        self.shared.context.ytdlp.tools().status().await
    }

    /// Pictures from several places at once, mixed. Pages start at 1. A place that takes too long is left
    /// out, and it only fails if nobody answers.
    pub async fn search_images(&self, query: &str, page: u32) -> Result<ImagePage, SourceError> {
        let page = page.max(1);
        let query = clean_query(query);
        if query.is_empty() || page > MAX_PAGE {
            return Ok(ImagePage::default());
        }
        let key = (query, page);
        if let Some(known) = self.shared.images.get(&key) {
            return Ok(known);
        }
        let (found, is_complete) = images::search(&self.shared.context, &key.0, page).await?;
        // Whoever was missing gets another chance.
        if is_complete {
            self.shared.images.put(key, found.clone());
        }
        Ok(found)
    }

    /// Downloads a picture of up to 50 MB. The link may also be that of a page which shows one.
    pub async fn fetch_image(&self, url: &str) -> Result<Picture, SourceError> {
        images::fetch(&self.shared.context, url).await
    }

    /// The FFmpeg to use, if there is one. The environment variable `SNAPCLUTCH_FFMPEG` can name a
    /// program, which goes before our own and before one that is installed in the system.
    pub async fn ffmpeg(&self) -> Option<PathBuf> {
        let tools = self.shared.context.ytdlp.tools();
        tools.ffmpeg().await.map(|tool| tool.path)
    }

    /// Installs our FFmpeg, or updates it, and answers with the one to use.
    pub async fn install_ffmpeg(
        &self,
        progress: impl Fn(f32) + Send + Sync,
    ) -> Result<PathBuf, SourceError> {
        let context = &self.shared.context;
        let tools = context.ytdlp.tools();
        tools.install_ffmpeg(&context.http, &progress).await
    }

    /// Installs yt-dlp and a JavaScript runtime, or updates them. Without a newer version this
    /// only costs one small request.
    pub async fn install_tools(
        &self,
        progress: impl Fn(f32) + Send + Sync,
    ) -> Result<ToolsStatus, SourceError> {
        let context = &self.shared.context;
        context
            .ytdlp
            .tools()
            .install(&context.http, &progress)
            .await
    }
}

/// One line with single spaces, so equal searches share a cache entry.
fn clean_query(query: &str) -> String {
    let query: String = query.chars().take(MAX_QUERY_CHARS).collect();
    let words = query.split(|c: char| c.is_whitespace() || c.is_control());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_queries() {
        assert_eq!(clean_query("  air \n horn\0 "), "air horn");
        assert_eq!(clean_query(&"a".repeat(500)).len(), MAX_QUERY_CHARS);
    }

    #[test]
    fn lists_each_source_once() {
        let sources = sources();
        assert_eq!(sources.len(), 10);
        assert!(sources.iter().all(|source| source.id != SourceId::Link));
    }

    /// yt-dlp is only asked when YouTube refuses, so the usual way never gets here.
    #[tokio::test]
    #[ignore = "needs the network and yt-dlp"]
    async fn ytdlp_can_replace_our_way_to_youtube() {
        let app = Sources::new(std::env::temp_dir().join("snapclutch-live"));
        let dir = test_support::TempDir::new("youtube-ytdlp");
        let page = parse_public("https://www.youtube.com/watch?v=jNQXAC9IVRw").unwrap();
        let started = std::time::Instant::now();
        let want = Want::Video { max_height: 1080 };
        let files = app.with_ytdlp(&page, None, dir.path(), want, &|_| ());
        let (video, sound) = files.await.unwrap();
        println!("{:.1?}: {video:?} {sound:?}", started.elapsed());
        assert!(std::fs::metadata(video).unwrap().len() > 100_000 && sound.is_some());
    }

    #[test]
    fn futures_can_move_between_threads() {
        fn check<T: Send>(_: T) {}
        let sources = Sources::new(PathBuf::new());
        let track = ImportTrack {
            title: String::new(),
            artist: None,
            duration: None,
            thumbnail: None,
            hit: None,
        };
        check(sources.search(SourceId::Deezer, "x", 1));
        check(sources.trending(SourceId::Deezer, 1));
        check(sources.resolve("x", |_| ()));
        let hit = Hit {
            source: SourceId::Link,
            id: String::new(),
            title: String::new(),
            author: None,
            duration: None,
            page_url: String::new(),
            audio_url: None,
            thumbnail: None,
            license: None,
        };
        check(sources.fetch(&hit, Path::new(""), Want::Sound, |_| ()));
        check(sources.match_track(&track));
        check(sources.install_tools(|_| ()));
        check(sources.tools_status());
        check(sources.install_ffmpeg(|_| ()));
        check(sources.search_images("x", 1));
        check(sources.fetch_image("x"));
    }
}
