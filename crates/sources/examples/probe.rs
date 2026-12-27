//! Tries the crate from the command line:
//!
//! ```text
//! cargo run -p snapclutch-sources --example probe -- search youtube air horn
//! cargo run -p snapclutch-sources --example probe -- fetch soundcloud thunder
//! cargo run -p snapclutch-sources --example probe -- resolve https://...
//! ```
//!
//! Tools and downloads go to `snapclutch-probe` in the system's temporary folder.

use std::error::Error;
use std::time::Instant;

use snapclutch_sources::{sources, Fetched, ImportTrack, SearchPage, SourceId, Sources, Want};

const USAGE: &str = "usage: probe sources | search <source> <query> | trending <source> \
| [video] fetch <source> <query> | resolve <link> | [video] download <link> | match <artist> <title> [seconds] \
| tools | install | ffmpeg";

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (want, args) = match args.split_first() {
        Some((&"video", rest)) => (Want::Video { max_height: 1080 }, rest),
        _ => (Want::Sound, &args[..]),
    };
    let folder = std::env::temp_dir().join("snapclutch-probe");
    let app = Sources::new(folder.clone());
    let downloads = folder.join("downloads");
    let started = Instant::now();
    match args {
        ["sources"] => println!("{:#?}", sources()),
        ["search", source, query @ ..] => {
            show(&app.search(parse(source)?, &query.join(" "), 1).await?);
        }
        ["trending", source] => show(&app.trending(parse(source)?, 1).await?),
        ["fetch", source, query @ ..] => {
            let page = app.search(parse(source)?, &query.join(" "), 1).await?;
            let hit = page.hits.first().ok_or("nothing found")?;
            println!("found in {:.1?}: {}", started.elapsed(), hit.page_url);
            let fetched = app.fetch(hit, &downloads, want, print_percent).await?;
            print_files(&fetched);
        }
        ["resolve", link] => {
            let import = app
                .resolve(link, |count| eprint!("\r{count} tracks "))
                .await?;
            println!(
                "\r{} {:?} \"{}\", {} tracks, truncated: {}",
                import.service,
                import.kind,
                import.title,
                import.tracks.len(),
                import.truncated
            );
            for track in import.tracks.iter().take(10) {
                print_line(&track.title, track.artist.as_deref(), track.duration);
            }
        }
        ["download", link] => {
            let import = app.resolve(link, |_| ()).await?;
            let hit = import.tracks.first().and_then(|track| track.hit.as_ref());
            let hit = hit.ok_or("this link has no audio, only names")?;
            let fetched = app.fetch(hit, &downloads, want, print_percent).await?;
            print_files(&fetched);
        }
        ["match", artist, title, duration @ ..] => {
            let track = ImportTrack {
                title: title.to_string(),
                artist: Some(artist.to_string()),
                duration: duration.first().map(|text| text.parse()).transpose()?,
                thumbnail: None,
                hit: None,
            };
            for found in app.match_track(&track).await? {
                print!("{:.2} ", found.confidence);
                let hit = found.hit;
                print_line(&hit.title, hit.author.as_deref(), hit.duration);
            }
        }
        ["tools"] => println!("{:?}", app.tools_status().await),
        ["ffmpeg"] => println!("{:?}", app.install_ffmpeg(print_percent).await?),
        ["install"] => println!("{:?}", app.install_tools(print_percent).await?),
        _ => return Err(USAGE.into()),
    }
    println!("{:.1?}", started.elapsed());
    Ok(())
}

fn print_files(fetched: &Fetched) {
    for file in [Some(&fetched.path), fetched.sound.as_ref()]
        .into_iter()
        .flatten()
    {
        let bytes = std::fs::metadata(file).map_or(0, |about| about.len());
        println!("{} ({bytes} bytes)", file.display());
    }
}

fn parse(source: &str) -> Result<SourceId, Box<dyn Error>> {
    Ok(serde_json::from_value(source.into())?)
}

fn print_percent(fraction: f32) {
    eprint!("\r{:3.0} % ", fraction * 100.0);
}

fn show(page: &SearchPage) {
    println!("{} hits, next page: {:?}", page.hits.len(), page.next);
    for hit in page.hits.iter().take(10) {
        print_line(&hit.title, hit.author.as_deref(), hit.duration);
    }
}

fn print_line(title: &str, author: Option<&str>, duration: Option<f32>) {
    let duration = duration.map_or("?".into(), |seconds| format!("{seconds:.1} s"));
    println!("  {title} | {} | {duration}", author.unwrap_or("-"));
}
