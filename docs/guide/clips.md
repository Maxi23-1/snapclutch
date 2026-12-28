# Clips and shortcuts

The replay remembers the last minute of your game. Nothing is a file until you say so.

1. Play. When Snapclutch finds a game, the box at the top shows its name and how much is ready to save.
2. Something good happens. Press <kbd>F8</kbd> **after** it.
3. A sound and a small line in the corner say that the clip is saved. It is in the library.

You can also click **Clip 30 s** at the top of the window.

The game is over, or it crashed? You still have a minute to press the key, unless another game starts.

## What is being recorded?

Click the box with the name of the game.

![The box at the top, opened: replay, microphone, picture, encoder, memory and missed frames](../images/status.webp)

Here you switch the replay and the microphone on and off, and see what is held in memory. *Frames missed* should stay at 0
or close to it. If it does not, see [Settings for performance](performance.md).

## Shortcuts

*Settings → Shortcuts* has all of them.

![All shortcuts with their keys](../images/settings-shortcuts.webp)

| | At first |
| --- | --- |
| Save a clip | <kbd>F8</kbd>, 30 seconds |
| Start or stop a recording | <kbd>Alt</kbd> <kbd>F7</kbd> |
| Pause the recording | not set |
| Bookmark this moment | <kbd>Alt</kbd> <kbd>F8</kbd> |
| Take a screenshot | <kbd>F7</kbd> |
| Snip the screen | <kbd>Shift</kbd> <kbd>Alt</kbd> <kbd>S</kbd> |
| Record a part of the screen | not set |
| Switch the replay on or off | not set |
| Mute the microphone | not set |
| Open Snapclutch | not set |

To change one, click its field and press the new keys. <kbd>Esc</kbd> leaves it as it was, <kbd>Backspace</kbd> clears it.

- **Several lengths.** Click **+** next to *Save a clip* and add another key, for example two minutes on <kbd>F9</kbd>. A
  clip can be 5 seconds to 10 minutes long, or *Everything* the replay holds.
- **Three ways to press.** *Press*, *Press twice* or *Hold*. One key can do three things.
- **Several keys at once**, such as <kbd>Q</kbd> and <kbd>E</kbd>, and the extra buttons of a mouse work too (Windows).
- On Windows the game still gets every key, so choose one that does nothing in it.

## How far back

*Settings → Recording → Replay length* is the most that a clip can reach back, from 15 seconds to 20 minutes. One minute
in the usual quality takes about 150 MB of memory.

![The settings for recording](../images/settings-recording.webp)

*While a game runs* keeps the replay only during games. *All the time* also keeps your desktop, so you can clip anything
on the screen.

## Sounds

Each sound is a track of its own: the game, your microphone, everything else. In *Settings → Sound* you can also give
**one program** its own track, such as your voice chat. Then you can turn down your friends in the finished clip without
losing the game.

![The settings for sound, with a level for each track](../images/settings-sound.webp)

## With your voice (Windows)

*Settings → Voice → Listen for a phrase* saves a clip when you say “clip that” or a phrase of your own. Windows itself
listens, on your computer, and only while the replay runs. It needs a language that Windows can recognise.

## From other programs

`snapclutch --clip 30` saves the last 30 seconds from a script, a stream deck or a desktop shortcut. There are also
`--record`, `--pause`, `--screenshot`, `--snip`, `--snip-video`, `--bookmark`, `--replay` and `--mic`.

Next: [Recording by hand](recording.md) · [The library](library.md)
