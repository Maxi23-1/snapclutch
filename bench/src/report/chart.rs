//! Charts as SVG files, once for light and once for dark pages. GitHub shows the right one through `<picture>`.

use super::compare::Spread;
use std::fmt::Write;

pub struct Row {
    pub name: String,
    pub value: Option<Spread>,
    /// The one that the page is about.
    pub main: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    /// For amounts, from zero on.
    Bar,
    /// For changes, which can go both ways.
    Dot,
}

pub struct Panel {
    pub title: String,
    pub unit: &'static str,
    pub mark: Mark,
    pub digits: usize,
    /// Values in here cannot be told apart from nothing.
    pub noise: Option<Spread>,
    pub rows: Vec<Row>,
}

pub struct Theme {
    pub name: &'static str,
    surface: &'static str,
    text: &'static str,
    quiet: &'static str,
    grid: &'static str,
    band: &'static str,
    main: &'static str,
    others: &'static str,
}

pub const THEMES: [Theme; 2] = [
    Theme {
        name: "light",
        surface: "#ffffff",
        text: "#191919",
        quiet: "#666666",
        grid: "#e2e2e2",
        band: "#f0f0f0",
        main: "#e8a401",
        others: "#8a8f98",
    },
    Theme {
        name: "dark",
        surface: "#0d1117",
        text: "#efefef",
        quiet: "#9c9c9c",
        grid: "#30363d",
        band: "#1b2129",
        main: "#e8a401",
        others: "#7d8590",
    },
];

const WIDTH: f64 = 880.0;
const NAMES: f64 = 190.0;
const GAP: f64 = 36.0;
const ROW: f64 = 34.0;
const TOP: f64 = 84.0;
/// Room for the number behind a mark.
const LABEL: f64 = 52.0;

/// A step of 1, 2 or 5 times a power of ten that divides `size` into about four.
fn step(size: f64) -> f64 {
    let raw = (size / 4.0).max(1e-6);
    let power = 10f64.powf(raw.log10().floor());
    let nice = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .find(|nice| raw <= nice * power);
    nice.unwrap_or(10.0) * power
}

/// Where an axis begins and ends, and the distance of its lines.
fn axis(panel: &Panel) -> (f64, f64, f64) {
    let spreads = panel
        .rows
        .iter()
        .filter_map(|row| row.value)
        .chain(panel.noise);
    let (mut least, mut most) = (0f64, 0f64);
    for spread in spreads {
        least = least.min(spread.least);
        most = most.max(spread.most);
    }
    if most - least < 1e-9 {
        most = 1.0;
    }
    let step = step(most - least);
    (
        (least / step).floor() * step,
        (most / step).ceil() * step,
        step,
    )
}

pub fn number(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    // There is no minus zero.
    let is_zero = text
        .trim_start_matches('-')
        .chars()
        .all(|one| one == '0' || one == '.');
    if is_zero {
        text.trim_start_matches('-').to_owned()
    } else {
        text.replace('-', "\u{2212}")
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

/// `title` says what is seen, `note` how to read it. All panels have the same rows.
pub fn draw(title: &str, note: &str, panels: &[Panel], theme: &Theme) -> String {
    let rows = panels
        .iter()
        .map(|panel| panel.rows.len())
        .max()
        .unwrap_or(0) as f64;
    let height = TOP + rows * ROW + 34.0;
    let count = panels.len() as f64;
    let wide = (WIDTH - NAMES - GAP * count) / count;
    let mut svg = String::new();
    let Theme {
        surface,
        text,
        quiet,
        grid,
        band,
        main,
        others,
        ..
    } = theme;
    // Writing to a string cannot fail.
    macro_rules! put { ($($part:tt)*) => { let _ = writeln!(svg, $($part)*); } }
    put!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {height}" width="{WIDTH}" height="{height}" role="img" aria-label="{}" font-family="system-ui, -apple-system, 'Segoe UI', Helvetica, Arial, sans-serif">"#,
        escape(&format!("{title}. {note}"))
    );
    put!(
        r#"<text x="0" y="18" font-size="16" font-weight="600" fill="{text}">{}</text>"#,
        escape(title)
    );
    put!(
        r#"<text x="0" y="38" font-size="12" fill="{quiet}">{}</text>"#,
        escape(note)
    );
    for (index, row) in panels
        .first()
        .map_or(&[][..], |panel| &panel.rows)
        .iter()
        .enumerate()
    {
        let y = TOP + (index as f64 + 0.5) * ROW + 4.5;
        let weight = if row.main { 600 } else { 400 };
        put!(
            r#"<text x="0" y="{y}" font-size="13" font-weight="{weight}" fill="{text}">{}</text>"#,
            escape(&row.name)
        );
    }
    for (index, panel) in panels.iter().enumerate() {
        let left = NAMES + index as f64 * (wide + GAP);
        let (from, to, step) = axis(panel);
        let room = wide - LABEL;
        let at = |value: f64| left + (value - from) / (to - from) * room;
        let bottom = TOP + rows * ROW;
        put!(
            r#"<text x="{left}" y="{}" font-size="12.5" font-weight="600" fill="{text}">{}</text>"#,
            TOP - 16.0,
            escape(&panel.title)
        );
        if let Some(noise) = panel.noise {
            let (one, other) = (at(noise.least.min(0.0)), at(noise.most.max(0.0)));
            put!(
                r#"<rect x="{one:.1}" y="{TOP}" width="{:.1}" height="{:.1}" fill="{band}"/>"#,
                (other - one).max(1.0),
                bottom - TOP
            );
        }
        let lines = ((to - from) / step).round() as usize;
        for line in 0..=lines {
            let value = from + line as f64 * step;
            let x = at(value);
            // Zero is where everything starts, so it is easier to see.
            let colour = if value.abs() < step / 1000.0 {
                quiet
            } else {
                grid
            };
            put!(
                r#"<line x1="{x:.1}" x2="{x:.1}" y1="{TOP}" y2="{bottom}" stroke="{colour}" stroke-width="1"/>"#
            );
            let digits = if step < 0.1 {
                2
            } else {
                usize::from(step < 1.0)
            };
            put!(
                r#"<text x="{x:.1}" y="{:.1}" font-size="11" text-anchor="middle" fill="{quiet}">{}</text>"#,
                bottom + 16.0,
                number(value, digits)
            );
        }
        for (index, row) in panel.rows.iter().enumerate() {
            let y = TOP + (index as f64 + 0.5) * ROW;
            let Some(spread) = row.value else {
                put!(
                    r#"<text x="{:.1}" y="{:.1}" font-size="12" fill="{quiet}">not measured</text>"#,
                    at(0.0) + 6.0,
                    y + 4.0
                );
                continue;
            };
            let colour = if row.main { main } else { others };
            let (least, most, x) = (at(spread.least), at(spread.most), at(spread.middle));
            match panel.mark {
                Mark::Bar => {
                    let begin = at(0.0);
                    let round = (x - begin).clamp(0.0, 4.0);
                    put!(
                        r#"<path d="M{begin:.1} {0:.1}H{1:.1}q{round:.1} 0 {round:.1} {round:.1}V{2:.1}q0 {round:.1} -{round:.1} {round:.1}H{begin:.1}z" fill="{colour}"/>"#,
                        y - 8.0,
                        x - round,
                        y + 8.0 - round
                    );
                    if most - least > 1.0 {
                        put!(
                            r#"<line x1="{least:.1}" x2="{most:.1}" y1="{y}" y2="{y}" stroke="{text}" stroke-width="1.5"/>"#
                        );
                    }
                }
                Mark::Dot => {
                    put!(
                        r#"<line x1="{least:.1}" x2="{most:.1}" y1="{y}" y2="{y}" stroke="{colour}" stroke-width="2" stroke-linecap="round"/>"#
                    );
                    put!(
                        r#"<circle cx="{x:.1}" cy="{y}" r="5" fill="{colour}" stroke="{surface}" stroke-width="2"/>"#
                    );
                }
            }
            put!(
                r#"<text x="{:.1}" y="{:.1}" font-size="12" fill="{text}">{}{}</text>"#,
                x.max(most).max(at(0.0)) + 9.0,
                y + 4.0,
                number(spread.middle, panel.digits),
                panel.unit
            );
        }
    }
    svg.push_str("</svg>\n");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_have_round_numbers() {
        assert_eq!(step(4.0), 1.0);
        assert_eq!(step(7.0), 2.0);
        assert_eq!(step(130.0), 50.0);
        assert!((step(0.3) - 0.1).abs() < 1e-12);
    }

    #[test]
    fn numbers_are_plain() {
        assert_eq!(number(-0.01, 1), "0.0");
        assert_eq!(number(-1.25, 1), "\u{2212}1.2");
        assert_eq!(number(12.0, 0), "12");
    }
}
