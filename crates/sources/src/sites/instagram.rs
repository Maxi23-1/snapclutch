//! Links to reels and other posts, which yt-dlp reads. Pages and search are empty or lead to the login
//! for visitors without an account.

use reqwest::Url;

use super::{direct, host_is, Context, Counter, LinkReader, Place, Site, Task};
use crate::net::parse_public;
use crate::{Hit, LinkImport, SearchPage, SourceError, SourceId, SourceInfo, Want};

pub(super) struct Instagram;

impl Site for Instagram {
    fn info(&self) -> SourceInfo {
        SourceInfo {
            id: SourceId::Instagram,
            name: "Instagram",
            has_trending: false,
            has_video: true,
            has_search: false,
        }
    }

    fn search<'a>(&'a self, _: &'a Context, _: &'a str, _: u32) -> Task<'a, SearchPage> {
        Box::pin(async { Err(SourceError::Unsupported("searching Instagram".into())) })
    }

    fn locate<'a>(&'a self, _: &'a Context, hit: &'a Hit, _: Want) -> Task<'a, Place> {
        Box::pin(async move {
            Ok(Place::YtDlp {
                page: parse_public(&hit.page_url)?,
                because: None,
            })
        })
    }
}

impl LinkReader for Instagram {
    fn accepts(&self, url: &Url) -> bool {
        host_is(url, "instagram.com")
    }

    fn read<'a>(
        &'a self,
        ctx: &'a Context,
        url: &'a Url,
        found: Counter<'a>,
    ) -> Task<'a, LinkImport> {
        Box::pin(direct::list(ctx, url, SourceId::Instagram, found))
    }
}
