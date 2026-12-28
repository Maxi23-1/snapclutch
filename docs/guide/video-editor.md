# The video editor

Click **Open in the editor** on a clip, or **Editor** on the left. Your clips are never changed: a project only remembers
what to do with them, and it saves itself after every change.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="../images/editor-light.webp">
  <img src="../images/editor-dark.webp" alt="The editor: things to add on the left, the preview, settings on the right and the timeline below">
</picture>

On the left are things to add, in the middle the preview, on the right the settings of what you selected, and below them the
timeline. **Main** is the track for your video. Layers above it lie on top. The sounds of a clip have tracks of their own.

## Cut

- **Add.** Drag clips from the left to the timeline, or drop files on it. **Files** opens more.
- **Split.** Go to a moment and press <kbd>S</kbd>. Click the piece you do not want and press <kbd>Del</kbd>. The rest
  closes up. <kbd>Shift</kbd> <kbd>Del</kbd> leaves a gap instead.
- **Trim.** Drag the end of a clip, or press <kbd>Q</kbd> to cut away what is before the playhead and <kbd>W</kbd> for
  what is after it.
- **Join.** Put clips next to each other, and they are one video. <kbd>Ctrl</kbd> <kbd>J</kbd> makes one piece again of
  pieces that were split.
- **Keep only a part.** Mark it with <kbd>I</kbd> and <kbd>O</kbd>, then press <kbd>Shift</kbd> <kbd>X</kbd>.

Everything can be undone with <kbd>Ctrl</kbd> <kbd>Z</kbd>.

## Make it vertical

Select nothing and look at the tab **Video**. *Shape of the video* has 16:9, 9:16, 1:1 and 4:5. *Make it vertical* does it in
one click:

- **Fill the screen** cuts off the sides.
- **All of it, blurred edges** keeps the whole picture.
- **Camera on top** puts your camera above the game. You draw a frame around it first.

![The montage as a vertical video with blurred edges](../images/editor-vertical.webp)

To cut a single clip to a shape, select it and open **Crop** in the tab **Picture**.

## Speed

Select a clip and open **Speed** in the tab **Picture**, or in the tab **Sound** for a sound by itself. <kbd>Shift</kbd> <kbd>F</kbd> freezes the picture at the playhead, and
<kbd>Shift</kbd> <kbd>R</kbd> plays a clip backwards.

## Text

Press <kbd>T</kbd>, or choose a style under **Text**. Drag the text in the preview. Font, colors, outline and animation are on
the right.

![A text in the preview and its settings](../images/editor-text.webp)

## Effects and transitions

**Effects** has ready-made looks, 60 picture effects and sound effects. Click one to put it on the selected clip. It then shows
up in the tab **Effects**, where you can change it, switch it off or drag it to another place.

![A clip in space with the look Neon night, made of three effects](../images/editor-effects.webp)

**Transitions** go onto a cut between two clips. Drag one there, or click it to use the nearest cut.

The small diamonds next to a setting set a key: set two at different times, and the value moves from one to the other.

## Sound

![A selected microphone clip and the settings of its sound](../images/editor-sound.webp)

- **Volume lines** (<kbd>V</kbd>) draw a line on each sound. Click it to add a point, then drag it. A double click
  removes one.
- **Even out the loudness** brings the selected sounds to about the same loudness.
- **Clean up** has *Voice only*, *Less noise*, *Karaoke*, *Only the singer* and *Cut silences*, which also takes out the
  picture that belongs to a pause.
- **Show beats** marks the beats of a song, so that cuts snap to them.
- The tab **Mix** has the volume and the effects of whole tracks.

## Music, sounds and videos from the web

Open **Online**, search or paste a link, and click the plus. It goes straight to the timeline.

![Results of a search in the panel Online](../images/editor-online.webp)

Links from YouTube, TikTok, Instagram and SoundCloud work, and so do songs from Spotify, Apple Music, Tidal and Deezer, which
are looked up by name on other sites. **Discover** on the left of the window has the same search with more room. Only use
what you are allowed to use. Most music belongs to somebody.

## Export

Press <kbd>Ctrl</kbd> <kbd>E</kbd> or click **Export**.

![The window Export with sizes for Discord](../images/export.webp)

- **To send** makes a file that [fits a size](sharing.md) and copies it.
- **As a file** lets you choose quality, size, frame rate and format, and saves to the library or anywhere.

If a part is marked with <kbd>I</kbd> and <kbd>O</kbd>, you can export only that.

## Keys

| | |
| --- | --- |
| <kbd>Space</kbd> | Play or pause |
| <kbd>J</kbd> <kbd>L</kbd> | Rewind and play faster |
| <kbd>←</kbd> <kbd>→</kbd> | One frame, with <kbd>Shift</kbd> one second |
| <kbd>↑</kbd> <kbd>↓</kbd> | Previous and next cut |
| <kbd>S</kbd> | Split |
| <kbd>Q</kbd> <kbd>W</kbd> | Cut away before or after the playhead |
| <kbd>Del</kbd> | Delete |
| <kbd>Ctrl</kbd> <kbd>D</kbd> | Duplicate |
| <kbd>T</kbd> | Add a text |
| <kbd>M</kbd> | Add a bookmark |
| <kbd>G</kbd> <kbd>N</kbd> | Close gaps, snap |
| <kbd>+</kbd> <kbd>-</kbd> <kbd>F</kbd> | Zoom, show everything |
| <kbd>Ctrl</kbd> <kbd>L</kbd> | Link or separate picture and sound |

<kbd>?</kbd> shows all of them.

Next: [Sharing on Discord](sharing.md)
