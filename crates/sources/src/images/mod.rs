//! Pictures for the image editor: a search that asks several places at once, and downloads.

mod fetch;
mod places;

use std::time::Duration;

use futures_util::stream::{FuturesUnordered, StreamExt};

pub(crate) use fetch::fetch;
pub(crate) use places::Templates;

use crate::sites::Task;
use crate::{Context, ImageHit, ImagePage, SourceError};

/// Whoever has not answered by then is left out, as long as somebody else found something. The first
/// search takes the longest, because it has to connect everywhere.
const PATIENCE: Duration = Duration::from_millis(3500);
/// The most that anybody gets.
const LIMIT: Duration = Duration::from_secs(12);

/// What one place found, and whether it has more.
struct Found {
    hits: Vec<ImageHit>,
    more: bool,
}

type Answer = Result<Found, SourceError>;

/// A page of results, and whether everybody answered.
pub(crate) async fn search(
    ctx: &Context,
    query: &str,
    page: u32,
) -> Result<(ImagePage, bool), SourceError> {
    let places: Vec<Task<'_, Found>> = vec![
        Box::pin(places::bing(ctx, query, page, false)),
        Box::pin(places::bing(ctx, query, page, true)),
        Box::pin(places::imgflip(ctx, query, page)),
        Box::pin(places::tenor(ctx, query, page)),
        Box::pin(places::openverse(ctx, query, page)),
        Box::pin(places::commons(ctx, query, page)),
    ];
    let answers = gather(places, PATIENCE, LIMIT).await;
    let is_complete = answers.iter().all(|answer| matches!(answer, Some(Ok(_))));
    Ok((mix(answers, page)?, is_complete))
}

/// The answers in the order of the questions. `None` for those that took too long.
async fn gather(
    places: Vec<Task<'_, Found>>,
    patience: Duration,
    limit: Duration,
) -> Vec<Option<Answer>> {
    let mut answers: Vec<Option<Answer>> = places.iter().map(|_| None).collect();
    let numbered = places.into_iter().enumerate();
    let mut open: FuturesUnordered<_> = numbered
        .map(|(place, task)| async move { (place, task.await) })
        .collect();
    let patience = tokio::time::sleep(patience);
    let limit = tokio::time::sleep(limit);
    tokio::pin!(patience, limit);
    let mut is_late = false;
    loop {
        let has_hits =
            |answer: &Option<Answer>| matches!(answer, Some(Ok(found)) if !found.hits.is_empty());
        if is_late && answers.iter().any(has_hits) {
            return answers;
        }
        tokio::select! {
            answer = open.next() => match answer {
                Some((place, answer)) => answers[place] = Some(answer),
                None => return answers,
            },
            () = &mut patience, if !is_late => is_late = true,
            () = &mut limit => return answers,
        }
    }
}

/// One from each place in turn, without repetitions. Fails only if nobody could answer.
fn mix(answers: Vec<Option<Answer>>, page: u32) -> Result<ImagePage, SourceError> {
    let mut lanes = Vec::new();
    let mut failure = None;
    let mut more = false;
    for answer in answers {
        match answer {
            Some(Ok(found)) => {
                more |= found.more;
                lanes.push(found.hits.into_iter());
            }
            Some(Err(error)) => failure = failure.or(Some(error)),
            None => failure = failure.or(Some(SourceError::Timeout)),
        }
    }
    if lanes.is_empty() {
        return Err(failure.unwrap_or(SourceError::Timeout));
    }
    let mut known = std::collections::HashSet::new();
    let mut hits = Vec::new();
    while !lanes.is_empty() {
        lanes.retain_mut(|lane| {
            let next = lane.find(|hit| known.insert(hit.url.clone()));
            let goes_on = next.is_some();
            hits.extend(next);
            goes_on
        });
    }
    Ok(ImagePage {
        next: (more && !hits.is_empty()).then_some(page + 1),
        hits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(url: &str) -> ImageHit {
        ImageHit {
            source: "Test".into(),
            id: url.into(),
            title: url.into(),
            author: None,
            license: None,
            page_url: url.into(),
            thumbnail: url.into(),
            url: url.into(),
            width: 1,
            height: 1,
        }
    }

    fn found(urls: &[&str], more: bool) -> Answer {
        let hits = urls.iter().map(|url| hit(url)).collect();
        Ok(Found { hits, more })
    }

    #[test]
    fn takes_turns_without_repeating() {
        let answers = vec![
            Some(found(&["a1", "a2", "a3"], false)),
            Some(Err(SourceError::Blocked)),
            Some(found(&["a1", "b1"], true)),
            None,
        ];
        let page = mix(answers, 1).unwrap();
        let urls: Vec<_> = page.hits.iter().map(|hit| hit.url.as_str()).collect();
        assert_eq!(urls, ["a1", "b1", "a2", "a3"]);
        assert_eq!(page.next, Some(2));
    }

    #[test]
    fn fails_only_if_all_do() {
        let failed = mix(vec![Some(Err(SourceError::Offline)), None], 1);
        assert_eq!(failed.unwrap_err(), SourceError::Offline);
        let nothing = mix(vec![None, Some(found(&[], true))], 1).unwrap();
        assert!(nothing.hits.is_empty() && nothing.next.is_none());
    }

    fn after(milliseconds: u64, answer: Answer) -> Task<'static, Found> {
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(milliseconds)).await;
            answer
        })
    }

    #[tokio::test]
    async fn a_slow_place_does_not_hold_up_the_others() {
        let (patience, limit) = (Duration::from_millis(100), Duration::from_secs(20));
        let started = std::time::Instant::now();
        let places = vec![
            after(60_000, found(&["slow"], false)),
            after(1, found(&["a"], false)),
        ];
        let answers = gather(places, patience, limit).await;
        assert!(answers[0].is_none() && answers[1].is_some());
        // Nobody waits once all have answered, and everybody waits for the first who finds something.
        let quick = gather(vec![after(1, found(&["a"], false))], limit, limit).await;
        assert!(quick[0].is_some());
        let places = vec![
            after(1, found(&[], false)),
            after(300, found(&["late"], false)),
        ];
        assert!(gather(places, patience, limit).await[1].is_some());
        assert!(started.elapsed() < Duration::from_secs(10));
        let never = vec![after(60_000, found(&["slow"], false))];
        assert!(gather(never, patience, patience).await[0].is_none());
    }
}
