//! Talks to the real sites, so it is skipped by default and may fail when one of them is down:
//!
//! ```text
//! cargo test -p snapclutch-sources --test live -- --ignored
//! ```
//!
//! Tools and downloads go to `snapclutch-live` in the system's temporary folder.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use snapclutch_sources::{
    Fetched, Hit, ImportTrack, LinkImport, LinkKind, SourceError, SourceId, Sources, Want,
};

/// Sources whose audio comes from YouTube.
const ONLY_NAMES: [SourceId; 3] = [SourceId::Spotify, SourceId::Tidal, SourceId::Deezer];

fn folder() -> PathBuf {
    std::env::temp_dir().join("snapclutch-live")
}

fn app() -> Sources {
    Sources::new(folder())
}

/// Searches, downloads the shortest result and checks that it is a real file.
async fn search_and_fetch(app: &Sources, source: SourceId, query: &str) {
    let started = Instant::now();
    let page = app.search(source, query, 1).await.unwrap();
    let searched = started.elapsed();
    let length = |duration: Option<f32>| duration.unwrap_or(f32::MAX);
    let hit = page
        .hits
        .iter()
        // Of songs, the first: the shortest are imitations that nobody else has.
        .take(if ONLY_NAMES.contains(&source) { 1 } else { 100 })
        .min_by(|a, b| length(a.duration).total_cmp(&length(b.duration)))
        .expect("no results");

    let progress = AtomicU32::new(0);
    let dir = folder().join(format!("{source:?}"));
    let report = |fraction: f32| progress.store(fraction.to_bits(), Ordering::Relaxed);
    let fetched = app.fetch(hit, &dir, Want::Sound, report).await.unwrap();
    let size = std::fs::metadata(&fetched.path).unwrap().len();
    let total = started.elapsed();
    println!("{source:?}: search {searched:.1?}, total {total:.1?}, {size} bytes");
    assert!(size > 1000);
    assert_eq!(f32::from_bits(progress.into_inner()), 1.0);
    assert!(fetched.path.starts_with(&dir));
    std::fs::remove_file(fetched.path).unwrap();
}

const FULL_HD: Want = Want::Video { max_height: 1080 };

/// Reads a link and downloads it, tells how long both took, and deletes the files.
async fn follow(app: &Sources, link: &str, want: Want) -> Result<Fetched, SourceError> {
    let started = Instant::now();
    let import = app.resolve(link, |_| ()).await?;
    let resolved = started.elapsed();
    let hit = import.tracks[0].hit.as_ref().expect("a hit");
    let dir = folder().join("links");
    let fetched = app.fetch(hit, &dir, want, |_| ()).await?;
    let total = started.elapsed();
    let files = [Some(&fetched.path), fetched.sound.as_ref()];
    for file in files.into_iter().flatten() {
        let size = std::fs::metadata(file).unwrap().len();
        let kind = file.extension().unwrap().to_string_lossy();
        println!("{want:?} {link}: link {resolved:.1?}, total {total:.1?}, {size} bytes of {kind}");
        assert!(size > 10_000);
        std::fs::remove_file(file).unwrap();
    }
    Ok(fetched)
}

#[tokio::test]
#[ignore = "needs the network"]
async fn videos_without_tools() {
    let app = Sources::new(folder().join("without-tools"));
    let hit = {
        let started = Instant::now();
        let page = app
            .search(SourceId::YouTube, "me at the zoo", 1)
            .await
            .unwrap();
        println!("search {:.1?}", started.elapsed());
        page.hits
            .into_iter()
            .find(|hit| hit.id == "jNQXAC9IVRw")
            .unwrap()
    };
    let video = follow(&app, &hit.page_url, FULL_HD).await.unwrap();
    assert!(video.path.extension().unwrap() == "mp4" && video.sound.is_some());
    let link = "https://www.tiktok.com/@patroxofficial/video/6742501081818877190";
    let video = follow(&app, link, FULL_HD).await.unwrap();
    assert_eq!(video.hit.source, SourceId::TikTok);
    assert!(video.path.extension().unwrap() == "mp4" && video.sound.is_none());
    follow(&app, link, Want::Sound).await.unwrap();
}

/// 32 MB, which only those visitors get that YouTube likes.
#[tokio::test]
#[ignore = "needs the network"]
async fn longer_videos_arrive_quickly() {
    let app = Sources::new(folder().join("without-tools"));
    let link = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";
    let video = follow(&app, link, Want::Video { max_height: 480 }).await;
    assert!(video.unwrap().sound.is_some());
}

/// While our own is not published, this is the one in the system.
#[tokio::test]
#[ignore = "needs a recent FFmpeg"]
async fn finds_ffmpeg() {
    let app = Sources::new(folder().join("without-tools"));
    let started = Instant::now();
    let status = app.tools_status().await;
    println!(
        "{:.1?}: {status:?}, {:?}",
        started.elapsed(),
        app.ffmpeg().await
    );
    assert!(status.ffmpeg.is_some());
    assert_eq!(app.install_ffmpeg(|_| ()).await.ok(), app.ffmpeg().await);
}

/// Install the tools first, with the test for that.
#[tokio::test]
#[ignore = "needs the network and yt-dlp"]
async fn videos_with_ytdlp() {
    let app = app();
    // The first one is silent.
    for (reel, sounds) in [
        ("https://www.instagram.com/reel/Chunk8-jurw/", false),
        ("https://www.instagram.com/reel/CDUMkliABpa/", true),
    ] {
        let video = follow(&app, reel, FULL_HD).await.unwrap();
        assert_eq!(video.hit.source, SourceId::Instagram);
        assert_eq!(video.sound.is_some(), sounds, "{reel}");
    }
}

const STREAMABLE: &str = "https://streamable.com/dnd1";

/// One clip of each site. All are tried before any failure counts. Reddit is not among them, because it
/// asks for an account.
#[tokio::test]
#[ignore = "needs the network and yt-dlp"]
async fn other_links() {
    let app = app();
    let mut failed = Vec::new();
    for link in [
        STREAMABLE,
        "https://clips.twitch.tv/FaintLightGullWholeWheat",
        "https://twitter.com/captainamerica/status/719944021058060289",
        "https://medal.tv/games/valorant/clips/jTBFnLKdLy15K",
    ] {
        if let Err(error) = follow(&app, link, FULL_HD).await {
            println!("{link}: {error}");
            failed.push(link);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[tokio::test]
#[ignore = "needs the network"]
async fn songs_have_music_videos() {
    let app = app();
    let dir = folder().join("music");
    let want = Want::Video { max_height: 240 };
    let query = "rick astley never gonna give you up";
    for source in [SourceId::Spotify, SourceId::YouTubeMusic] {
        let page = app.search(source, query, 1).await.unwrap();
        let started = Instant::now();
        let fetched = app.fetch(&page.hits[0], &dir, want, |_| ()).await.unwrap();
        println!("{source:?}: {:.1?}, {:?}", started.elapsed(), fetched.path);
        assert!(fetched.sound.is_some());
    }
    let page = app.search(SourceId::MyInstants, "horn", 1).await.unwrap();
    let nothing = app.fetch(&page.hits[0], &dir, want, |_| ()).await;
    assert!(matches!(nothing, Err(SourceError::Unsupported(_))));
    std::fs::remove_dir_all(dir).unwrap();
}

async fn resolve(link: &str, service: &str, kind: LinkKind, at_least: usize) -> LinkImport {
    let import = app().resolve(link, |_| ()).await.unwrap();
    assert_eq!(import.service, service);
    assert_eq!(import.kind, kind);
    assert!(import.tracks.len() >= at_least, "{}", import.tracks.len());
    assert!(import.tracks.iter().all(|track| !track.title.is_empty()));
    import
}

#[tokio::test]
#[ignore = "needs the network"]
async fn sites_without_tools() {
    let app = app();
    search_and_fetch(&app, SourceId::MyInstants, "air horn").await;
    search_and_fetch(&app, SourceId::Voicemod, "air horn").await;
    search_and_fetch(&app, SourceId::SoundCloud, "air horn sound").await;
    search_and_fetch(&app, SourceId::YouTube, "air horn sound effect").await;
    search_and_fetch(&app, SourceId::YouTubeMusic, "bad bunny dtmf").await;
    for source in ONLY_NAMES {
        search_and_fetch(&app, source, "daft punk one more time").await;
    }
}

/// Searching again and importing several at once used to get YouTube to refuse.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the network"]
async fn youtube_keeps_working() {
    let dir = folder().join("many");
    // Without the tools, so that they cannot hide a refusal.
    let app = Sources::new(folder().join("without-tools"));
    let mut hits = Vec::new();
    for query in ["vine boom", "bad bunny", "bruh sound", "daft punk"] {
        // Whole songs, because short sounds arrive even when the rest is refused.
        let source = [SourceId::YouTube, SourceId::YouTubeMusic][hits.len() / 3 % 2];
        let page = app.search(source, query, 1).await.unwrap();
        let fits = |hit: &Hit| hit.duration.is_some_and(|seconds| seconds < 300.0);
        hits.extend(page.hits.into_iter().filter(fits).take(3));
    }
    let downloads = hits.into_iter().map(|hit| {
        let (app, dir) = (app.clone(), dir.clone());
        tokio::spawn(async move { app.fetch(&hit, &dir, Want::Sound, |_| ()).await.map(drop) })
    });
    for download in downloads.collect::<Vec<_>>() {
        assert_eq!(download.await.unwrap(), Ok(()));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
#[ignore = "needs the network"]
async fn installs_the_tools() {
    let status = app().install_tools(|_| ()).await.unwrap();
    assert!(status.ready, "{status:?}");
}

#[tokio::test]
#[ignore = "needs the network"]
async fn pages_and_trending() {
    let app = app();
    for source in [
        SourceId::YouTube,
        SourceId::MyInstants,
        SourceId::Voicemod,
        SourceId::SoundCloud,
        SourceId::YouTubeMusic,
        SourceId::Spotify,
        SourceId::Tidal,
        SourceId::Deezer,
    ] {
        let first = app.search(source, "horn", 1).await.unwrap();
        let next = first.next.expect("no second page");
        let second = app.search(source, "horn", next).await.unwrap();
        assert!(!second.hits.is_empty(), "{source:?}");
        assert!(
            // Now and then a site repeats one.
            second
                .hits
                .iter()
                .filter(|hit| first.hits.iter().all(|known| known.id != hit.id))
                .count()
                > second.hits.len() / 2,
            "{source:?}"
        );
    }
    for source in [
        SourceId::MyInstants,
        SourceId::Voicemod,
        SourceId::Spotify,
        SourceId::Tidal,
        SourceId::Deezer,
    ] {
        let hits = app.trending(source, 1).await.unwrap().hits;
        assert!(!hits.is_empty(), "{source:?}");
        assert!(hits.iter().any(|hit| hit.thumbnail.is_some()), "{source:?}");
    }
}

#[tokio::test]
#[ignore = "needs the network"]
async fn track_lists() {
    use LinkKind::{Playlist, Single};
    let list = "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M";
    resolve(list, "Spotify", Playlist, 20).await;
    let track = "https://open.spotify.com/track/11dFghVXANMlKmJXsNCbNl";
    resolve(track, "Spotify", Single, 1).await;
    let album = "https://www.deezer.com/en/album/302127";
    assert!(!resolve(album, "Deezer", Playlist, 14).await.truncated);
    let album = "https://music.apple.com/us/album/merry-christmas/585972750";
    resolve(album, "Apple Music", Playlist, 10).await;
    let album = "https://tidal.com/browse/album/58990510";
    resolve(album, "TIDAL", Playlist, 12).await;
}

#[tokio::test]
#[ignore = "needs the network"]
async fn matches_a_song() {
    let track = ImportTrack {
        title: "Never Gonna Give You Up".into(),
        artist: Some("Rick Astley".into()),
        duration: Some(213.0),
        thumbnail: None,
        hit: None,
    };
    let matches = app().match_track(&track).await.unwrap();
    assert!(matches[0].confidence > 0.9, "{matches:?}");
    assert!(matches[0].hit.title.contains("Never Gonna"));
}

#[tokio::test]
#[ignore = "needs the network"]
async fn refuses_redirects_to_private_addresses() {
    // Public names that resolve to 127.0.0.1.
    for link in [
        "https://localtest.me/a.mp3",
        "https://127.0.0.1.nip.io/a.mp3",
    ] {
        let result = app().resolve(link, |_| ()).await;
        let expected = SourceError::Unsupported("not a public https link".into());
        assert_eq!(result, Err(expected), "{link}");
    }
}

#[tokio::test]
#[ignore = "needs the network"]
async fn cancelling_leaves_nothing_behind() {
    let app = app();
    for (source, want) in [
        (SourceId::SoundCloud, Want::Sound),
        (SourceId::YouTube, Want::Video { max_height: 480 }),
    ] {
        let page = app.search(source, "rain song", 1).await.unwrap();
        let length = |hit: &&Hit| hit.duration.unwrap_or(0.0) as u32;
        let songs = page
            .hits
            .iter()
            .filter(|hit| (60..1800).contains(&length(hit)));
        let longest = songs.max_by_key(length).unwrap();
        let dir = folder().join("cancelled");
        let begun = tokio::sync::Notify::new();
        tokio::select! {
            result = app.fetch(longest, &dir, want, |_| begun.notify_one()) => {
                panic!("{source:?} finished: {result:?}")
            }
            () = begun.notified() => {}
        }
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "{source:?}");
    }
    let import = app.resolve(STREAMABLE, |_| ()).await.unwrap();
    let hit = import.tracks[0].hit.as_ref().unwrap();
    let dir = folder().join("cancelled");
    let begun = tokio::sync::Notify::new();
    tokio::select! {
        result = app.fetch(hit, &dir, FULL_HD, |_| begun.notify_one()) => {
            panic!("yt-dlp finished: {result:?}")
        }
        () = begun.notified() => {}
    }
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "yt-dlp");
}

#[tokio::test]
#[ignore = "needs the network"]
async fn pictures_are_found() {
    let app = Sources::new(folder().join("without-tools"));
    for query in [
        "minecraft creeper",
        "drake meme",
        "fire sticker",
        "game controller",
    ] {
        let started = Instant::now();
        let page = app.search_images(query, 1).await.unwrap();
        let mut places = std::collections::BTreeMap::new();
        for hit in &page.hits {
            *places.entry(hit.source.as_str()).or_insert(0) += 1;
            assert!(hit.width > 0 && hit.height > 0, "{hit:?}");
        }
        println!("{query}: {:.1?}, {places:?}", started.elapsed());
        assert!(page.hits.len() > 30);
        // One of each place.
        for place in places.keys() {
            let hit = page.hits.iter().find(|hit| hit.source == *place).unwrap();
            let started = Instant::now();
            match app.fetch_image(&hit.url).await {
                Ok(it) => println!(
                    "  {place}: {:.1?}, {} bytes of {}, {:?}",
                    started.elapsed(),
                    it.bytes.len(),
                    it.mime,
                    hit.license
                ),
                Err(error) => println!("  {place}: {error}, {}", hit.url),
            }
        }
    }
    let first = app.search_images("cat", 1).await.unwrap();
    let second = app.search_images("cat", first.next.unwrap()).await.unwrap();
    let is_new =
        |hit: &&snapclutch_sources::ImageHit| first.hits.iter().all(|it| it.url != hit.url);
    let new = second.hits.iter().filter(is_new).count();
    println!("second page: {} pictures, {new} new", second.hits.len());
    assert!(new > second.hits.len() / 2);
}

#[tokio::test]
#[ignore = "needs the network"]
async fn links_lead_to_pictures() {
    let app = Sources::new(folder().join("without-tools"));
    let mut failed = Vec::new();
    for link in [
        "https://i.imgflip.com/30b1gx.jpg",
        "https://imgur.com/gallery/cT9ov",
        "https://imgur.com/bxTPF0I",
        "https://giphy.com/gifs/cat-typing-JIX9t2j0ZTN9S",
        "https://tenor.com/view/minecraft-gif-26185587",
        "https://www.pinterest.com/pin/664281013778109217/",
        "https://commons.wikimedia.org/wiki/File:Xbox_360_wired_controller_1.jpg",
    ] {
        let started = Instant::now();
        match app.fetch_image(link).await {
            Ok(it) => println!(
                "{link}: {:.1?}, {} bytes of {}",
                started.elapsed(),
                it.bytes.len(),
                it.mime
            ),
            Err(error) => {
                println!("{link}: {error}");
                failed.push(link);
            }
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
    let inside = app.fetch_image("https://localtest.me/a.png").await;
    assert!(matches!(inside, Err(SourceError::Unsupported(_))));
}
