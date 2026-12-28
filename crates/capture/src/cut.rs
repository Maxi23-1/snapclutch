//! Cuts pauses out of a recording, by nothing but the times of its packets.
//!
//! Pictures and sounds come out of their encoders at different moments, so a pause is not "from now on". It
//! begins at one time for all streams, and what belongs before it is still taken when it arrives later. After a
//! pause the file goes on with a key frame, and the time between is taken off everything that follows.

use snapclutch_replay::{Packet, Time};
use std::{collections::VecDeque, io};

/// Older parts of the recording than this get nothing any more.
const PARTS: usize = 3;
/// Sound that waits for a key frame. The slowest system sends one within a few seconds.
const LONGEST_WAIT: Time = 8_000_000_000;
/// Something comes several times per second. After a hole like this the computer slept, and the clock went on.
const SLEPT: Time = 10_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Running,
    Paused,
    /// Going on as soon as there is a key frame.
    Waiting,
}

/// A piece without a pause.
struct Part {
    start: Time,
    /// `None` while it goes on.
    end: Option<Time>,
    /// What its times lose, which is the length of all pauses before it.
    shift: Time,
}

/// Where a stream of sound stands in the file.
#[derive(Clone, Copy, Default)]
struct Sound {
    next: Option<Time>,
    /// Number of the part it is in, and how much its packets move to follow the last one without a gap.
    part: u64,
    snap: Time,
}

struct Held {
    stream: usize,
    pts: Time,
    duration: Time,
    data: Vec<u8>,
}

pub struct Cut {
    state: State,
    parts: VecDeque<Part>,
    /// Number of the newest part.
    number: u64,
    sounds: Vec<Sound>,
    held: VecDeque<Held>,
    /// End of the newest packet of any stream.
    newest: Time,
    /// The same when it was told to go on. What was before that has lost its sound already.
    resumed: Time,
    /// Start and end of the pictures in the file.
    file: Option<(Time, Time)>,
}

impl Cut {
    pub fn new() -> Self {
        Self {
            state: State::Running,
            parts: VecDeque::from([Part {
                start: Time::MIN,
                end: None,
                shift: 0,
            }]),
            number: 0,
            sounds: Vec::new(),
            held: VecDeque::new(),
            newest: 0,
            resumed: 0,
            file: None,
        }
    }

    pub fn is_paused(&self) -> bool {
        self.state == State::Paused
    }

    /// It wants to go on and has no key frame for that yet.
    pub fn is_waiting(&self) -> bool {
        self.state == State::Waiting
    }

    /// Length of the file so far, without the pauses.
    pub fn length(&self) -> Time {
        self.file.map_or(0, |(start, end)| end - start)
    }

    pub fn pause(&mut self) {
        // Sound never stops, so its newest packet says what time it is even if the picture stands still.
        if let (State::Running, Some(part)) = (self.state, self.parts.back_mut()) {
            part.end = Some(self.newest);
        }
        self.state = State::Paused;
        self.held.clear();
    }

    /// The next key frame has to be asked for by the caller.
    pub fn resume(&mut self) {
        if self.state == State::Paused {
            self.resumed = self.newest;
            self.state = State::Waiting;
        }
    }

    /// Hands on what belongs into the file, with the times it has there.
    pub fn push(
        &mut self,
        packet: &Packet,
        out: &mut dyn FnMut(&Packet) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.state == State::Running && self.newest > 0 && packet.pts - self.newest > SLEPT {
            self.pause();
            self.resume();
        }
        self.newest = self.newest.max(packet.pts + packet.duration);
        if self.state != State::Waiting {
            return self.place(packet, out);
        }
        let end = self.parts.back().and_then(|part| part.end).unwrap_or(0);
        if packet.stream == 0 && packet.key && middle(packet) >= self.resumed.max(end) {
            let old = self.parts.back().map_or(0, |part| part.shift);
            // Right after the last picture. If that is long ago, the picture stood still until the pause.
            let last = self.file.map_or(end, |(_, last)| last + old);
            let place = if last >= end - packet.duration {
                last
            } else {
                end
            };
            let shift = old + packet.pts - place;
            self.parts.push_back(Part {
                start: packet.pts,
                end: None,
                shift,
            });
            if self.parts.len() > PARTS {
                self.parts.pop_front();
            }
            self.number += 1;
            self.state = State::Running;
            let mut result = self.place(packet, out);
            for held in std::mem::take(&mut self.held) {
                let packet = Packet {
                    stream: held.stream,
                    pts: held.pts,
                    dts: held.pts,
                    duration: held.duration,
                    key: true,
                    data: &held.data,
                };
                result = result.and(self.place(&packet, out));
            }
            return result;
        }
        if packet.stream > 0 && middle(packet) >= end {
            // Encoders of sound can be faster than those of pictures, and this may be from after the key frame.
            while (self.held.front()).is_some_and(|old| packet.pts - old.pts > LONGEST_WAIT) {
                self.held.pop_front();
            }
            self.held.push_back(Held {
                stream: packet.stream,
                pts: packet.pts,
                duration: packet.duration,
                data: packet.data.to_vec(),
            });
            return Ok(());
        }
        self.place(packet, out)
    }

    fn place(
        &mut self,
        packet: &Packet,
        out: &mut dyn FnMut(&Packet) -> io::Result<()>,
    ) -> io::Result<()> {
        let is_picture = packet.stream == 0;
        // It goes where most of it belongs.
        let time = middle(packet);
        let found = (self.parts.iter().rev().zip((0..=self.number).rev()))
            .find(|(part, _)| time >= part.start)
            .filter(|(part, _)| part.end.is_none_or(|end| time < end));
        let Some((part, number)) = found else {
            return Ok(());
        };
        let mut moved = -part.shift;
        if is_picture {
            let (pts, end) = (packet.pts + moved, packet.pts + moved + packet.duration);
            match &mut self.file {
                Some((_, last)) => *last = end.max(*last),
                None if packet.key => self.file = Some((pts, end)),
                None => {}
            }
        } else {
            if self.sounds.len() <= packet.stream {
                self.sounds.resize(packet.stream + 1, Sound::default());
            }
            let sound = &mut self.sounds[packet.stream];
            if let (Some(next), true) = (sound.next, sound.part != number) {
                // The pauses do not end where packets do. Up to one packet is moved, which nobody can hear and
                // which does not add up, because every part begins with the right time.
                let gap = next - (packet.pts + moved);
                if gap > packet.duration / 2 {
                    return Ok(());
                }
                sound.snap = if gap >= -packet.duration { gap } else { 0 };
            }
            sound.part = number;
            moved += sound.snap;
            sound.next = Some(packet.pts + moved + packet.duration);
        }
        out(&Packet {
            pts: packet.pts + moved,
            dts: packet.dts + moved,
            ..*packet
        })
    }
}

fn middle(packet: &Packet) -> Time {
    packet.pts + packet.duration / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Time = 1_000_000;
    const PICTURE: Time = 1_000_000_000 / 60;
    const SOUND: Time = 1024 * 1_000_000_000 / 48_000;

    struct Written {
        stream: usize,
        pts: Time,
        /// When it really was.
        real: Time,
        key: bool,
    }

    /// Records for `length`. Pictures come out after `picture_delay` and sounds after `sound_delay`. Each order
    /// is a moment and whether to pause.
    fn record(
        length: Time,
        picture_delay: Time,
        sound_delay: Time,
        orders: &[(Time, bool)],
    ) -> (Vec<Written>, Cut) {
        const START: Time = 7_000 * MS;
        let mut events: Vec<(Time, usize, Time)> = Vec::new();
        events.extend((0..length / PICTURE).map(|n| (n * PICTURE + picture_delay, 0, n * PICTURE)));
        for stream in [1, 2] {
            // The second sound does not begin with the first.
            let first = (stream - 1) * 5 * MS;
            events.extend((0..length / SOUND).map(|n| {
                let time = first + n * SOUND;
                (time + SOUND + sound_delay, stream as usize, time)
            }));
        }
        events.sort();
        let mut orders = orders.iter().peekable();
        let (mut cut, mut written, mut want_key) = (Cut::new(), Vec::new(), Some(0));
        let mut key = None;
        for (now, stream, time) in events {
            while let Some((at, pause)) = orders.next_if(|(at, _)| *at <= now) {
                if *pause {
                    cut.pause();
                } else {
                    cut.resume();
                    want_key = Some(*at);
                }
            }
            // Only a picture that was not in the encoder yet can become one.
            if stream == 0 && want_key.is_some_and(|since| time >= since) {
                (key, want_key) = (Some(time), None);
            }
            let packet = Packet {
                stream,
                pts: START + time,
                dts: START + time,
                duration: if stream == 0 { PICTURE } else { SOUND },
                key: stream > 0 || key == Some(time) || (time / PICTURE) % 60 == 0,
                data: &time.to_le_bytes(),
            };
            cut.push(&packet, &mut |packet| {
                let real = Time::from_le_bytes(packet.data.try_into().unwrap());
                written.push(Written {
                    stream: packet.stream,
                    pts: packet.pts - START,
                    real,
                    key: packet.key,
                });
                Ok(())
            })
            .unwrap();
        }
        (written, cut)
    }

    fn check(written: &[Written], pauses: usize) {
        for stream in 0..3 {
            let own: Vec<&Written> = written.iter().filter(|one| one.stream == stream).collect();
            let length = if stream == 0 { PICTURE } else { SOUND };
            let mut jumps = 0;
            for pair in own.windows(2) {
                let step = pair[1].pts - pair[0].pts;
                assert!(step >= length - MS / 1000, "{stream} overlaps");
                assert!(
                    step <= length * 2,
                    "{stream} has a hole of {} ms",
                    step / MS
                );
                if pair[1].real - pair[0].real > length * 3 {
                    jumps += 1;
                    assert!(stream > 0 || pair[1].key, "goes on without a key frame");
                }
            }
            assert_eq!(jumps, pauses, "stream {stream}");
        }
        // At every moment sound and picture have lost the same time.
        for sound in written.iter().filter(|one| one.stream > 0) {
            let nearest = (written.iter().filter(|one| one.stream == 0))
                .min_by_key(|one| (one.real - sound.real).abs())
                .unwrap();
            let apart = (sound.real - sound.pts) - (nearest.real - nearest.pts);
            assert!(apart.abs() <= SOUND, "{} ms apart", apart as f64 / 1e6);
        }
    }

    #[test]
    fn without_a_pause_nothing_changes() {
        let (written, cut) = record(3_000 * MS, 20 * MS, 15 * MS, &[]);
        check(&written, 0);
        assert!(written.iter().all(|one| one.pts == one.real));
        assert_eq!(cut.length(), 3_000 * MS / PICTURE * PICTURE);
    }

    #[test]
    fn pauses_are_cut_out_and_everything_stays_in_sync() {
        // Sound can be slower or faster than the pictures.
        for (picture_delay, sound_delay) in [(5, 100), (90, 0), (30, 15)] {
            let orders = [
                (1_003 * MS, true),
                (2_511 * MS, false),
                (4_207 * MS, true),
                (4_990 * MS, false),
                (6_123 * MS, true),
                (9_001 * MS, false),
            ];
            let delays = (picture_delay * MS, sound_delay * MS);
            let (written, cut) = record(11_000 * MS, delays.0, delays.1, &orders);
            check(&written, 3);
            let recorded = 1_003 + (4_207 - 2_511) + (6_123 - 4_990) + (11_000 - 9_001);
            let off = cut.length() / MS - recorded;
            assert!(off.abs() < 250, "{off} ms");
        }
    }

    #[test]
    fn a_sleeping_computer_is_cut_out() {
        const HOUR: Time = 3_600_000 * MS;
        // Whatever comes first when it wakes up.
        for order in [[0, 1], [1, 0]] {
            let (mut cut, mut times) = (Cut::new(), [Vec::new(), Vec::new()]);
            for index in 0..200 {
                let slept = if index < 100 { 0 } else { 20 * HOUR };
                for stream in order {
                    let packet = Packet {
                        stream,
                        pts: HOUR + slept + index * 20 * MS,
                        dts: HOUR + slept + index * 20 * MS,
                        duration: 20 * MS,
                        key: stream > 0 || index % 50 == 0,
                        data: &[],
                    };
                    cut.push(&packet, &mut |packet| {
                        times[packet.stream].push(packet.pts);
                        Ok(())
                    })
                    .unwrap();
                }
            }
            for times in &times {
                assert_eq!(times.len(), 200);
                assert!(times.windows(2).all(|pair| pair[1] - pair[0] == 20 * MS));
            }
            assert_eq!(cut.length(), 4_000 * MS);
        }
    }

    #[test]
    fn changing_ones_mind_at_once_loses_little() {
        let orders = [(1_000 * MS, true), (1_001 * MS, false), (1_002 * MS, true)];
        let (written, mut cut) = record(2_000 * MS, 20 * MS, 15 * MS, &orders);
        assert!(cut.is_paused());
        assert!(written.iter().all(|one| one.real <= 1_100 * MS));
        cut.resume();
        assert!(!cut.is_paused());
    }

    #[test]
    fn a_pause_before_the_first_picture_is_no_problem() {
        let orders = [(0, true), (500 * MS, false)];
        let (written, cut) = record(2_000 * MS, 20 * MS, 15 * MS, &orders);
        let first = written.iter().find(|one| one.stream == 0).unwrap();
        assert!(first.key && first.real >= 480 * MS);
        assert!((cut.length() / MS - 1_500).abs() < 60);
    }
}
