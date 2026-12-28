# Solving problems

## Windows or macOS warns about the file

The installers are not signed yet. On Windows, choose **More info**, then **Run anyway**. On macOS, open
*System Settings → Privacy & Security* and choose **Open Anyway**. Only do that with files from
[the releases of this project](https://github.com/Maxi23-1/snapclutch/releases/latest).

## The key does nothing

- Does the box at the top say *Waiting for a game*? Then no game was found. [Add it](games.md#add-a-game), or choose *Settings →
  Recording → All the time*.
- Does it say *Replay is off*? Click it and switch the replay on.
- Does the game run as administrator? Windows then keeps its keys from other programs. Start the game without these rights,
  or start Snapclutch as administrator too.
- Is the key also used by something else, such as another recorder? Try another one in *Settings → Shortcuts*.
- On Linux with Wayland, set up the key in your desktop: it should run `snapclutch --clip 30`.

## The clip is not in its folder

If the clips folder is full, missing or read-only at the moment of the key, Snapclutch saves the clip in your videos folder
instead, or in its own data folder if that does not work either. It tells you so, and the box at the top says it too. The clip is
in the library as always: right-click it to see the file.

## “There is nothing to save yet”

The replay had only just started. Wait a few seconds after a game begins or after you switch the replay on.

## “Not recording” or “No graphics card or driver could record”

Update the driver of your graphics card and restart the computer. Then go to *Settings → About → This
computer* and click **Test again**. On Linux, make sure that gpu-screen-recorder is installed.

## The clip shows the wrong thing

- **Black, or only the menu.** Some games open several windows. Switch on *Settings → Recording → Record the whole
  screen*.
- **Pale or odd colors.** Your screen probably shows HDR. Snapclutch records in ordinary colors and converts the
  brightness, which never looks quite the same.

## A sound is missing

- Click the box at the top. It says if your microphone or another sound is not recorded right now.
- Look at the levels in *Settings → Sound* while something plays (Windows).
- Is the microphone switched on there and in the box at the top? Is the right one chosen under **Microphone**?
- You only hear yourself on one side? Switch on **Both ears hear the microphone**.
- Other programs play only the first sound of a file with several. Use **Copy** or **Save as…**, which mix them into one.

## Discord does not take the clip

- Use **Copy** in Snapclutch and not the file from the folder. Only the copy is made to fit.
- Check that the size fits your account: 20 MB for free, 50 MB with Nitro Basic. [More about sizes](sharing.md).
- Discord sometimes counts differently. Raise *Settings → Sharing → Room to spare*.
- It uploads but does not play? Set *Format for sharing* back to H.264.

## “This needs two free programs”

Editing, sharing and downloads need FFmpeg and yt-dlp, which are fetched at the first start. If that did not work,
open **Discover** and click **Download them**. If you have FFmpeg 7 or newer on your computer and it can be found from a command
line, Snapclutch uses that.

## A download from a site fails

Sites change often. Try again a moment later: Snapclutch gets the newest yt-dlp when a download fails. Private videos and
those that need a login cannot be opened.

## The disk is full

![The settings for storage with a warning that little space is left](../images/folder-full.webp)

Empty the trash, choose a folder on another disk, or set **Most space for clips** in *Settings → Storage and files*.

## The computer crashed while recording

Start Snapclutch again. It saves what was already written, and the recording shows up in the library. For this it needs FFmpeg.

## Start from zero

End Snapclutch with a right click on its icon next to the clock and **Quit**. In the portable version, delete the folder `data`
next to the program. This removes settings, albums and projects. Your clips are in their own folder and stay.

## Still stuck?

[Report it](https://github.com/Maxi23-1/snapclutch/issues/new/choose). The version, the graphics card, its driver, the
game and what you did just before help the most. *Settings → About* has the version and **Report a problem**.
