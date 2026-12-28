# Install and first start

Get the file for your system from the
[latest release](https://github.com/Maxi23-1/snapclutch/releases/latest).

## Windows 10 and 11

**With the installer.** Open the file that ends in `_x64-setup.exe`. It installs for your user only and does not ask for
an administrator. Windows may say *Windows protected your PC*, because the file is not signed yet. Choose **More info**,
then **Run anyway**.

**Portable.** Unpack the file that ends in `_x64-portable.zip` into any folder you can write to, such as one on your
desktop, but not *Program Files*. Open Snapclutch there. Settings and projects stay in the folder `data` next to it.
To update, unpack the new version over the old one.

The window needs WebView2, which Windows 11 and most computers with Windows 10 already have. If it is missing, the
installer gets it from Microsoft, and the portable version tells you where to find it.

## macOS 13 or later

> Nobody has tried this version on a real Mac yet. [What to expect](../PLATFORMS.md)

Open the `.dmg` and drag Snapclutch into *Applications*. The first time, macOS refuses to open it. Go to
*System Settings → Privacy & Security* and choose **Open Anyway**. Then allow it under *Screen & System Audio Recording*
in the same place, and start it again.

## Linux

> Nobody has tried this version on a real Linux desktop yet. [What to expect](../PLATFORMS.md)

Take the `.AppImage`, the `.deb` or the `.rpm`. Recording is done by
[gpu-screen-recorder](https://git.dec05eba.com/gpu-screen-recorder/about/) 5.0 or later, so install that too. On Wayland,
programs cannot listen for keys everywhere. Add a shortcut in the settings of your desktop that runs
`snapclutch --clip 30`.

## The first start

Snapclutch asks a few things. All of them can be changed later, and **Skip, use the usual settings** is a fine answer too.

![The first page of the introduction, where a key catches a moment](../images/welcome-hello.webp)

**1. Your computer.** A test of a few seconds shows what your graphics card can record. The best choice is already made.

![The result of the test, with the qualities Light, Balanced, High and Ultra](../images/welcome-computer.webp)

**2. How do you want to record?** *Always ready* keeps the last moments, and a key saves them. *By hand* does nothing until
you press the key for recording. You can use both.

![The choice between Always ready and By hand](../images/welcome-mode.webp)

**3. Your key and how far back.** <kbd>F8</kbd> and 30 seconds, unless you choose something else. On Windows the game still
gets the key too.

**4. What should be heard.** Your voice, voice chat and music. Say something and see if the bar moves.

![Switches for the microphone, other sounds and the sound after saving](../images/welcome-sound.webp)

**5. Where should everything be saved?** Usually `Videos\Snapclutch`, with a folder for each game.

![The chosen folder and how much fits on the disk](../images/welcome-folder.webp)

**6. Try it once.** **Make a test clip** records your screen for a few seconds. Leave **Start with the computer** on if you
want the replay to be ready without thinking about it.

Meanwhile Snapclutch gets FFmpeg and yt-dlp, two free programs for editing and fetching videos. Recording and
saving clips work without them.

## Where is it now?

Next to the clock. Closing the window does not end Snapclutch: click the icon to open it again, or right-click it for
**Save clip**, **Start recording**, **Take a snip**, **Open clips folder** and **Quit**. If closing should end it, switch
off *Settings → Language and start → Keep recording when the window closes*.

Next: [Clips and shortcuts](clips.md)
