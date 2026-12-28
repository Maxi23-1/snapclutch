//! The command line, which a second launch forwards to the running app. On Wayland this is how desktop
//! shortcuts reach Snapclutch.

use crate::app::App;
use snapclutch_core::Action;

/// Added by the system when it starts the app at sign-in.
pub const AUTOSTART: &str = "--autostart";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    pub hidden: bool,
    pub autostart: bool,
    pub quit: bool,
    pub actions: Vec<(Action, Option<u32>)>,
}

impl Request {
    /// Unknown arguments are ignored, so a shortcut made for a newer version still opens the app.
    pub fn parse<S: AsRef<str>>(arguments: &[S]) -> Self {
        let mut request = Self::default();
        let mut arguments = arguments.iter().map(AsRef::as_ref).peekable();
        while let Some(argument) = arguments.next() {
            let action = match argument {
                "--hidden" => {
                    request.hidden = true;
                    continue;
                }
                AUTOSTART => {
                    request.autostart = true;
                    continue;
                }
                "--quit" => {
                    request.quit = true;
                    continue;
                }
                "--clip" => Action::Clip,
                "--record" => Action::ToggleRecording,
                "--pause" => Action::PauseRecording,
                "--screenshot" => Action::Screenshot,
                "--snip" => Action::Snip,
                "--snip-video" => Action::SnipVideo,
                "--bookmark" => Action::Bookmark,
                "--replay" => Action::ToggleReplay,
                "--mic" => Action::ToggleMic,
                _ => continue,
            };
            // `--clip` alone saves everything there is.
            let seconds = match action {
                Action::Clip => arguments.peek().and_then(|next| next.parse().ok()),
                _ => None,
            };
            if seconds.is_some() {
                arguments.next();
            }
            request.actions.push((action, seconds));
        }
        request
    }

    /// A launch that only asks for something to happen leaves the window alone.
    pub fn wants_window(&self) -> bool {
        !self.hidden && !self.quit && self.actions.is_empty()
    }
}

impl App {
    pub fn perform(&self, request: &Request) {
        for (action, seconds) in &request.actions {
            self.act(*action, *seconds);
        }
        if request.quit {
            self.handle.exit(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_understood() {
        let request = Request::parse(&["--clip", "30", "--record", "--wat", "--clip"]);
        let expected = [
            (Action::Clip, Some(30)),
            (Action::ToggleRecording, None),
            (Action::Clip, None),
        ];
        assert_eq!(request.actions, expected);
        assert!(!request.wants_window());
        assert!(Request::parse(&["--unknown"]).wants_window());
        assert!(!Request::parse(&["--hidden"]).wants_window());
        assert!(Request::parse(&[AUTOSTART]).autostart);
    }
}
