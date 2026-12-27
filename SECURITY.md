# Security

Please report security problems privately through
[GitHub's form](https://github.com/Maxi23-1/snapclutch/security/advisories/new) rather than in an issue.

Worth knowing when you look for them:

- Snapclutch never injects anything into a game and never reads the memory of one.
- FFmpeg, yt-dlp and its JavaScript runtime are downloaded once, checked against checksums and run as separate
  programs. Files from outside are only ever decoded by them, not inside the recorder.
- Voice phrases are recognised by Windows on your computer. They are off until you switch them on.
- Automatic clips for League of Legends and Counter-Strike 2 use what those games offer on this computer only, and
  are off until you switch them on for a game.
