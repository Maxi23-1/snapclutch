//! What a key, a phrase, the tray or the command line can set off.

use crate::{app::App, error::Kind, notice::Notice, record::Why};
use snapclutch_core::Action;
use snapclutch_snip::Mode;

impl App {
    /// May take a moment, so not on a thread that others wait for.
    pub fn act(&self, action: Action, seconds: Option<u32>) {
        // Each of these tells the user by itself how it went.
        let result = match action {
            Action::Clip => self.save_clip(seconds, Why::Asked).map(drop),
            Action::Screenshot => self.take_screenshot().map(drop),
            Action::ToggleRecording => self.toggle_full_recording().inspect_err(|_| {
                self.give_notice(Notice::Failed);
            }),
            Action::PauseRecording => {
                let paused = self.full_recording().is_some_and(|(_, paused)| paused);
                self.pause_recording(!paused).inspect_err(|error| {
                    self.give_notice(if error.kind == Kind::NothingRecorded {
                        Notice::NothingRecorded
                    } else {
                        Notice::Failed
                    });
                })
            }
            Action::Snip => self.snip(Mode::Photo),
            Action::SnipVideo => self.snip(Mode::Video),
            Action::Bookmark => {
                let result = self.mark_moment("");
                self.give_notice(match result {
                    Ok(()) => Notice::Marked,
                    Err(_) => Notice::NothingRecorded,
                });
                result
            }
            Action::ToggleReplay => {
                self.toggle_replay();
                self.give_notice(if self.is_replay_on() {
                    Notice::ReplayOn
                } else {
                    Notice::ReplayOff
                });
                Ok(())
            }
            Action::ToggleMic => {
                let muted = !self.is_mic_muted();
                self.mute_mic(muted);
                self.give_notice(if muted { Notice::MicOff } else { Notice::MicOn });
                Ok(())
            }
            Action::OpenWindow => {
                self.show_window();
                Ok(())
            }
        };
        if let Err(error) = result {
            eprintln!("{action:?}: {error:?}");
        }
    }
}
