# Competitors, Discord limits and performance measurements

Research date: **27 December 2026**. All links were opened on that day unless marked "search result only".

How to read this file:

- **unverified** means no source was found or opened that settles the point. It does not mean the feature is absent. Do not turn an "unverified" cell into a "no" in the public README.
- **Vendor** means the figure comes from the company that sells the product. **Third party** means a site that is not the vendor.
- Tags such as [D1] link to the source list at the end.

## Summary

1. **The brief is right about Discord.** The free limit went from 10 to 20 in August 2026 ([D1]). Support pages say "MB"; the developer documentation says **20 MiB** ([D4], [D5]). Snapclutch should treat the limit as 20 MiB but leave a safety margin.
2. Paid limits: **Nitro Basic 50 MB, Nitro 1 GB** (up from 500 MB), **server level 2 50 MB, level 3 100 MB** ([D1], [D2], [D3], [D6]).
3. **H.264 is the safe default for Discord.** Discord lists H.264, HEVC and AV1 in MP4 as uploadable ([D1]), but publishes no per-platform playback table, and an Overwolf help page says the Discord player does not support AV1 ([P6]). VP9 is not mentioned by Discord.
4. **Discord now has its own clipping feature** (Clips and Auto Clips): early access for Nitro members on Windows, free rollout announced for 2027 ([D7], [D8]). The README comparison should include it.
5. Among the tools checked, the only other **open-source** ones are OBS Studio (GPL-2.0-or-later) and gpu-screen-recorder (GPL-3.0-only, Linux only). OBS lists no clip editor ([O1]).
6. **Compress to a target size**: confirmed only for SteelSeries Moments, from a 2022 vendor blog post ([SS1]). **Copy the finished clip to the clipboard**: confirmed only for Steam ([ST1]). For the other tools both are unverified, so do not claim Snapclutch is the only one.
7. The best independent performance measurement is LTT Labs, August 2026 ([B1]). It disagrees sharply with a vendor test on Xbox Game Bar ([B2]).

## Part 1: Discord

### Upload limits

| Account or server | Limit per file | Source | Date shown on the page |
|---|---|---|---|
| Free | 20 MB (developer docs: 20 MiB) | [D1], [D4], [D5] | [D1] edited 30 Sep 2026; [D5] entry dated 3 Sep 2026; [D4] none seen |
| Nitro Basic | 50 MB | [D1], [D2] | [D2] edited 16 Dec 2026 |
| Nitro | 1 GB | [D1], [D2], [D6] | [D6] 22 Oct 2026 |
| Server, unboosted | no server perk, so the member's own limit applies | [D3] | [D3] edited 14 Sep 2026 |
| Server level 1 (2 boosts) | no upload perk listed | [D3] | 14 Sep 2026 |
| Server level 2 (7 boosts) | 50 MB for all members, in that server | [D3] | 14 Sep 2026 |
| Server level 3 (14 boosts) | 100 MB for all members, in that server | [D3] | 14 Sep 2026 |
| Experiment, some servers | 250 MB, bought as "Larger File Uploads" (5 boosts) | [D3] | 14 Sep 2026 |

Notes:

- The limit applies to each file, and may be higher for a user depending on Nitro status or the server's boost tier ([D4]).
- Discord says it is experimenting with limits and some users may get larger ones ([D1]).
- **MB or MiB:** the developer documentation says "20 MiB" and records the change as "from 10 MiB to 20 MiB" ([D4], [D5]). Support pages write "MB". No page was found that states the exact byte count for the Nitro or boost tiers.
- **Size check:** since August 2026, mobile checks the size before compression, as desktop already did ([D1]).
- **Stale official pages:** the image upload help page still says files must be under 10MB ([D9]), and the Nitro article still has a question about "more than 10MB" ([D2]). Cite [D1] instead.
- **Announcement:** Discord's X post of August 2026 was seen only as a search result title ([D10]); the page was not opened. The 13 August date comes from third-party coverage and is unverified. The FAQ itself says "As of August 2026" ([D1]).

### Inline video playback

| Codec (in MP4) | Discord's own statement | Desktop | Web | Mobile |
|---|---|---|---|---|
| H.264 | listed as a supported upload ([D1]) | plays; on Windows the OS AVC codec is "required for ... playing most file attachments" ([D11]) | unverified | unverified |
| HEVC | listed as a supported upload ([D1]) | unverified (depends on OS codecs, [D11]) | unverified | unverified |
| AV1 | listed as a supported upload ([D1]) | **conflicting**: [D1] lists it, [P6] says the Discord player does not support it | unverified | unverified |
| VP9 | not mentioned on [D1] | unverified | unverified | unverified |

How well this is documented: **poorly.**

- [D1] is a list of common upload types, not a playback guarantee, and it does not split by platform.
- The desktop app relies on codecs supplied by the operating system ([D11]).
- The desktop app decodes video in hardware only, and videos under 64 pixels on any edge do not play ([D12]).
- [P6] is a third party's help page (modified 10 November 2026). It may predate Discord's current player; Discord was rolling out a new attachment player in November 2026 ([D13]).
- Before the README or the app promises inline playback for HEVC, AV1 or VP9, upload test files and check them on desktop, web, Android and iPhone.

### Discord Clips (extra competitor)

Early access for Nitro members, Windows desktop only ([D7]). Manual clips of 30 s, 60 s or 2 min; Auto Clips keeps a temporary last 60 s and saves at most three highlights per session ([D7], [D8]). Clips are saved on the PC; the editor trims, switches game and voice audio on or off, and adds text and images; sharing is through Discord ([D7]). General rollout "in 2027" ([D8]). Codecs, resolution and frame rate: unverified. Proprietary; needs a Discord account.

## Part 2: comparison

### Table A: Medal, OBS Studio, NVIDIA App, Xbox Game Bar, Steam Game Recording

| | Medal | OBS Studio (replay buffer) | NVIDIA App (Instant Replay) | Xbox Game Bar | Steam Game Recording |
|---|---|---|---|---|---|
| Price | Free; Premium $9.99/month, or $7.99/month billed yearly [M1] | Free [O1] | Free; login optional, needed only for rewards [N1] | Built into Windows [B1]; no price page opened | No paid tier mentioned [ST1] |
| Behind the paid plan | Original-quality uploads of unlimited length, no ads, subtitles, downloads without watermark [M1], [M2], [M3] | No paid plan [O1] | No paid plan found [N1] | unverified | No paid plan found [ST1] |
| License | Proprietary [M4] | GPL-2.0-or-later [O2] | Proprietary [N5] | Proprietary (unverified, no licence page opened) | Proprietary [ST4] |
| Platforms | Windows, Android, iOS [M5] | Windows 10/11, macOS 13+, Linux [O1] | Windows 10/11, NVIDIA GPU [N2] | Windows [B1] | Windows, Linux/SteamOS including Steam Deck [ST1], [ST2]; macOS unverified |
| Account required | Vendor pages differ: the getting-started text says to create one [M5]; the Terms say the services can be used with or without one [M4] | unverified (none mentioned on [O1]) | No [N1] | unverified | Yes, a Steam account; records only games run through Steam [ST1], [ST4] |
| Longest replay buffer | "up to 20 minutes" [M6] (hotkey settings list 15 s to 5 min or custom [M7]) | 21,600 s (6 h) in settings, also capped by memory: at most 75% of installed RAM in the automatic estimate path [O3], [O4] | unverified. 20 minutes is widely repeated but was on no NVIDIA page opened | unverified. LTT Labs says 30 s to 20 min [B1]; other guides say 10 min | Set by the user; default 120 min (third party [ST5]); maximum unverified |
| Max resolution | 4K [M7] | unverified | Manual recording: 8K HDR at 30 fps or 4K HDR at 120 fps [N3]. Whether Instant Replay matches is unverified | unverified | Up to 4K with HEVC (third party, beta-era article [ST3]) |
| Max FPS | 144 [M8] | unverified | 240 (ShadowPlay, RTX 40/50, app 11.0.8) [N4]; Instant Replay at 240 unverified | 60 (third party, January 2019 [B3]) | unverified; default 60 [ST5] |
| Codecs | H.264 (default), H.265, AV1 early access [M8] | H.264, HEVC, AV1 with NVENC [O5] | H.264, HEVC, AV1 (RTX 40 and later); AV1 covers Instant Replay [N3], [N4] | MP4 files [X1]; codec unverified | H.264, HEVC [ST2]; AV1 unverified |
| Separate audio tracks | Yes, per application ("Specific Apps") [M9] | Yes, up to 6 [O6] | Yes: microphone as a separate recording [N6] | unverified | unverified (community reports say a single track; not checked) |
| Buffer lives in | RAM or disk, user's choice [M10] (article from December 2022) | RAM, with a "Maximum Memory" setting [O4] | Temporary files on disk, inferred from a release-note fix [N4] | "local cache" [B1]; RAM or disk unverified | Disk, up to a chosen limit [ST1] |
| Editor | Trim, split, montage, text, GIFs, effects, per-track volume, vertical crop [M9], [M11], [M12] | None listed [O1] | Gallery to view and sort [N6]; editing unverified | unverified | Cut clips on a timeline, markers [ST1] |
| Compress to target size | unverified | unverified | unverified | unverified | unverified |
| Copies clip to clipboard | unverified | unverified | unverified | unverified | **Yes** [ST1] |
| Watermark | Local files never; downloads of uploaded clips carry one on the free plan [M3] | unverified (none mentioned) | unverified | unverified | unverified |
| Ads | Yes on free, removed by Premium [M2], [M13] | unverified (none mentioned) | unverified | unverified | unverified |

### Table B: Outplayed, SteelSeries Moments, AMD Adrenalin, gpu-screen-recorder

| | Outplayed | SteelSeries Moments | AMD Adrenalin (Instant Replay) | gpu-screen-recorder |
|---|---|---|---|---|
| Price | Free with ads; Premium $8.99/month or $71.88/year [P1], [P2] | "a free app" (vendor blog, December 2022 [SS1]) | unverified (ships with AMD's driver software [A1]) | Free [G3] |
| Behind the paid plan | No ads, layout options, fullscreen mode, removing the editor watermark [P1] | unverified | unverified | No paid plan found [G1] |
| License | Proprietary [P7] | Proprietary (unverified, no licence page opened) | Proprietary [A3] | GPL-3.0-only [G1], [G2] |
| Platforms | Windows 10/11 [P2] | Windows; not on Mac [SS2]; Linux unverified | AMD GPUs [B1]; operating systems unverified on [A1] | Linux, X11 and Wayland; AMD, Intel, NVIDIA [G1] |
| Account required | Yes, free Overwolf account; recording continues while logged out [P2] | The 2022 vendor blog says "log in or create an account" [SS1]; current requirement unverified. Clips are not tied to the account [SS3] | unverified | unverified (none mentioned [G1]) |
| Longest replay buffer | Manual hotkey: last 15 s to 10 min [P8]; automatic highlights up to 180 s before an event [P4] | 5 min (vendor blog, 2022 [SS1]) | 20 min [A1] (page dated 11 November 2024) | 86,400 s (24 h) [G4] |
| Max resolution | unverified | 1440p (vendor blog, 2022 [SS1]) | Up to 2160p in record settings [A1] | Original size or a set limit [G4]; maximum unverified |
| Max FPS | unverified | Configurable [SS1]; maximum unverified | 60 [A1] | Configurable, default 60 [G4]; maximum unverified |
| Codecs | AV1 can be recorded [P6]; full list unverified | unverified | AV1, HEVC, AVC [A1] | H.264, HEVC, AV1, VP8, VP9; audio Opus, AAC and others [G1], [G4] |
| Separate audio tracks | Yes: game and microphone [P5] | unverified; the editor changes volume, and chat volume with Sonar [SS1] | Microphone can be saved to a separate **file** [A1] | `-a` can be repeated, and `\|` merges sources into one [G4] |
| Buffer lives in | RAM by default, disk optional [P3] | unverified | unverified (replay files go to the media folder [A1]) | RAM by default, disk optional [G4] |
| Editor | Trim, slice, merge into montage, crop, volume [P4b] | Trim, volume or mute, text and GIFs [SS1] | unverified | UI has a section-based trim editor [G5] and cropping since 7.0.2 [G3] |
| Compress to target size | unverified (uploads limited to 400 MB [P6]) | **Yes**: choose a file size when sharing (2022 article, with old Discord sizes [SS1]) | unverified | unverified |
| Copies clip to clipboard | unverified | unverified (the 2022 article drags the clip into Discord [SS1]) | unverified | unverified (a command can run on each saved file [G5]) |
| Watermark | On recordings, can be switched off before recording (both plans); editor projects need Premium to remove it [P1], [P4c] | A "Moments tag" overlay on clips can be switched off [SS4] | unverified | unverified (none mentioned) |
| Ads | Yes on free [P1], [P2] | unverified | unverified | unverified (none mentioned) |

## Notes and conflicts

- **Medal's help center is partly out of date.** The Premium FAQ chart (modified 5 September) still gives 20 minutes free and 24 hours Premium uploads, up to 4K 144 fps [M2]. The June 2026 blog post says Premium went from 30 minutes to unlimited [M1]. Use [M1] for price and upload length. The help center also showed a temporary outage banner when read.
- **Outplayed contradicts itself on hosting.** Its account plans article (16 September 2026) says free uploads are hosted for 3 months [P4a]; its Premium page says no expiry on either plan [P1].
- **Outplayed formats:** its share article sets a 400 MB limit for uploads and Discord sharing [P6].
- **Steam's support article** dates from the beta period (embedded timestamp July 2024) [ST1]. Its share link expires after 2 days.
- **SteelSeries** pages at steelseries.com refused automated requests (HTTP 403) except the blog post. Its specifications here are four years old. Verify in the app before publishing them.
- **Xbox Game Bar** is the weakest column. Microsoft's and Xbox's capture help pages render only in a browser and could not be read. Open [X2] in a browser before publishing anything about it.
- **NVIDIA's** maximum replay length, editor, clipboard, watermark and ads need checking in the app itself.
- **AMD's** record article is from November 2024. LTT Labs also reports that ReLive records a single display unless Eyefinity is set up [B1].

## Part 3: published performance measurements

### LTT Labs (independent), 24 August 2026, Steam added 1 September [B1]

- **Hardware:** Ryzen 7 7800X3D, 32 GB DDR5, Samsung 980 PRO 2TB, Windows 11; Radeon RX 9060 XT 8 GB and GeForce RTX 5060 8 GB.
- **Method:** Cyberpunk 2077, F1 24 and Red Dead Redemption 2 at 1080p and 1440p; H.264 hardware encoding, 60 fps, 6 Mbps where settable (Game Bar "Standard", about 15 Mbps; Steam "Low", 6 Mbps at 1080p and 12 Mbps at 1440p). Screen recording only, no streaming. **This measures recording, not a replay buffer on its own.**
- **Baselines (geometric mean):** AMD 119 fps at 1080p, 87 at 1440p; NVIDIA 108 and 78.

| Tool | Reported FPS cost |
|---|---|
| Xbox Game Bar | "frequently only losing 1 FPS on average" |
| Steam Recording | AMD 3 to 5%; NVIDIA 3% at both resolutions |
| ShadowPlay (NVIDIA) | 97% of baseline average and 1% low, both resolutions |
| ReLive (AMD) | 4% at 1080p, 7% at 1440p |
| OBS Studio (game capture) | AMD 13% and 17%; NVIDIA 5% and 19% (the 19% is pulled down by F1 24) |
| Streamlabs | AMD 18% and 20%; NVIDIA 11% and 19% |

### Ascent (vendor of a competing recorder), March 2026, updated 11 December 2026 [B2]

- **Hardware and method:** Ryzen 5 5600X, RTX 3070, 16 GB; League of Legends, 1080p, maximum graphics, uncapped; FrameView; three 5-minute runs averaged. Codec and bitrate were not found on the page.

| Recorder | Average FPS | Cost |
|---|---|---|
| none | 342 | |
| Ascent | 339 | 0.9% |
| ShadowPlay | 337 | 1.5% |
| OBS (NVENC) | 335 | 2.0% |
| Medal | 318 | 7.0% |
| Xbox Game Bar | 306 | 10.5% |
| OBS (x264) | 289 | 15.5% |

A second test on the same page (Deadlock, 1080p60, Ryzen 9 9950X3D, RTX 5070 Ti): Medal used 1,269 MiB of RAM and 1.78% CPU; Outplayed with Overwolf 2,004 MiB and 4.49%; Ascent 480 MiB and 1.03%.

### Older or weaker figures

- **PCWorld, 31 January 2019** [B3], Game Bar recording on a low-budget test PC: Metro: Last Light 58.33 to 54.33 fps; The Division 56.3 to 54.9; Hitman 39.43 to 37.74. Old software.
- **gpu-screen-recorder's author** (vendor) states a cost of "less than 1% to 2%" at 4K 60 fps, with no hardware or method given [G1].
- **Medal** (vendor) states 100 to 400 MB of RAM while recording, with no method given [B4].
- **Valve** gives no figure; it says systems without NVIDIA or AMD graphics encode on the CPU and may see a noticeable impact [ST1].
- **SteelSeries Moments:** no published measurement found.

The two tests disagree on Game Bar (about 1 fps against 10.5%), in different games on different hardware. Quote either one only with its setup.

## Sources

All opened 27 December 2026 unless marked.

**Discord**
- [D1] File Attachments FAQ, edited 30 Sep 2026
- [D2] What are Nitro & Nitro Basic?, edited 16 Dec 2026
- [D3] Server Boosting FAQ, edited 14 Sep 2026
- [D4] Developer documentation, API reference, "Uploading Files"
- [D5] Developer change log, "Default File Upload Limit Increase", 3 Sep 2026
- [D6] Discord Update: October 22, 2026
- [D7] Clips and Auto Clips FAQ, edited 23 Nov 2026
- [D8] Introducing Auto Clips, 23 Nov 2026
- [D9] How do I upload images and GIFs?, edited 11 Jun 2026
- [D10] Discord post on X (**search result only, not opened**)
- [D11] Microsoft Store Codecs for Discord, edited 27 Jan 2026
- [D12] Known issue: small videos won't play in the desktop app, edited 16 Jul 2026
- [D13] Modernizing the Video Playback Experience, 2 Nov 2026

**Medal**
- [M1] Blog: Same Price, More Stuff (June 2026)
- [M2] Medal Premium FAQ, modified 5 Sep
- [M3] Author Watermarks FAQ, modified 10 Sep 2025
- [M4] Terms
- [M5] What is Medal and how to create an account, modified 1 Sep
- [M6] How to record and make clips, modified 12 Dec 2025
- [M7] Getting to know Medal's settings, modified 24 Feb
- [M8] Video quality settings guide, modified 7 Oct 2025
- [M9] Multi-track recording, modified 24 Feb
- [M10] What is the recording buffer?, modified 23 Dec 2022
- [M11] Medal's advanced video editor, modified 23 Sep
- [M12] How to trim, split and duplicate clips
- [M13] Premium page

**OBS Studio** (source read from the `master` branch; latest release then was 33.0.3, 22 Nov 2026)
- [O1] obsproject.com
- [O2] GitHub repository
- [O3] Settings form (`simpleRBSecMax`, maximum 21600)
- [O4] Settings code (75% of memory; "Maximum Memory")
- [O5] NVENC plugin (h264, hevc, av1)
- [O6] `MAX_AUDIO_MIXES 6`

**NVIDIA**
- [N1], [N6] NVIDIA App launch article, 12 Nov 2024
- [N2] NVIDIA App FAQ (system requirements)
- [N3] NVIDIA App product page
- [N4] Release highlights (11.0.8 and earlier)
- [N5] License for customer use of software

**Xbox**
- [X1] Use a screen reader to record your screen with Xbox Game Bar
- [X2] Adjust capture settings (**page body could not be read**)

**Steam**
- [ST1] Steam Support: Steam Game Recording
- [ST2] Steam client news feed (HEVC and PipeWire fixes)
- [ST3] PC Gamer: 4K and ultrawide support (third party, 2024 beta)
- [ST4] Steam Subscriber Agreement
- [ST5] Tom's Guide: how to record Steam games (third party)

**Outplayed**
- [P1] Premium page
- [P2] Download page
- [P3] Outplayed FAQ, "Recording Buffer", modified 16 Sep 2026
- [P4] Capture modes, modified 27 Nov 2026
- [P4a] Account plans, modified 16 Sep 2026
- [P4b] Video editor, modified 16 Sep 2026
- [P4c] Removing the watermark, modified 27 Nov 2026
- [P5] Audio outside Outplayed, modified 27 Nov 2026
- [P6] Sharing clips FAQ, modified 10 Nov 2026
- [P7] Overwolf terms
- [P8] outplayed.tv home page

**SteelSeries**
- [SS1] Vendor blog: how to record gameplay, 19 Dec 2022
- [SS2] What GG features work on Mac?, edited 10 Nov 2026
- [SS3] I can't find my Moments clips, edited 5 Mar 2026
- [SS4] Enable or disable the Moments tag, edited 2 Jun 2026

**AMD**
- [A1] Record (DH3-023), last updated 11 Nov 2024
- [A3] AMD Software EULA

**gpu-screen-recorder**
- [G1] Project README
- [G2] UI README (licence)
- [G3] Flathub listing (7.0.2, 22 Dec 2026)
- [G4] Arch manual page
- [G5] UI README (editor, commands on saved files)

**Performance**
- [B1] LTT Labs
- [B2] Ascent blog (vendor)
- [B3] PCWorld Game Bar review
- [B4] Medal "low CPU game recording" page (vendor)

[D1]: https://support.discord.com/hc/en-us/articles/25444343291031-File-Attachments-FAQ
[D2]: https://support.discord.com/hc/en-us/articles/115000435108-What-are-Nitro-Nitro-Basic
[D3]: https://support.discord.com/hc/en-us/articles/360028038352-Server-Boosting-FAQ
[D4]: https://docs.discord.com/developers/reference#uploading-files
[D5]: https://docs.discord.com/developers/change-log
[D6]: https://discord.com/blog/discord-update-october-22-2026
[D7]: https://support.discord.com/hc/en-us/articles/16861982215703
[D8]: https://discord.com/blog/introducing-auto-clips
[D9]: https://support.discord.com/hc/en-us/articles/211866427-How-do-I-upload-images-and-GIFs
[D10]: https://twitter.com/discord/status/2087987317298360489
[D11]: https://support.discord.com/hc/en-us/articles/37976724130711-Microsoft-Store-Codecs-for-Discord
[D12]: https://support.discord.com/hc/en-us/articles/42015072654231
[D13]: https://discord.com/blog/modernizing-the-video-playback-experience-at-discord
[M1]: https://medal.tv/blog/posts/same-price-more-stuff-check-out-the-updates-to-medal-premium
[M2]: https://support.medal.tv/support/solutions/articles/48001218475-medal-premium-faq
[M3]: https://support.medal.tv/support/solutions/articles/48000959998-author-watermarks-faq
[M4]: https://medal.tv/terms
[M5]: https://support.medal.tv/support/solutions/articles/48001147502-what-is-medal-and-how-to-create-an-account
[M6]: https://support.medal.tv/support/solutions/articles/48001157618-how-to-record-and-make-clips
[M7]: https://support.medal.tv/support/solutions/articles/48001271487-getting-to-know-medal-s-settings
[M8]: https://support.medal.tv/support/solutions/articles/48001159618-video-quality-settings-guide
[M9]: https://support.medal.tv/support/solutions/articles/48001220541-multi-track-recording
[M10]: https://support.medal.tv/support/solutions/articles/48001165759-what-is-the-recording-buffer-
[M11]: https://support.medal.tv/support/solutions/articles/48001275437-medal-s-advanced-video-editor
[M12]: https://support.medal.tv/support/solutions/articles/48001211535-how-to-trim-split-and-duplicate-clips
[M13]: https://medal.tv/premium
[O1]: https://obsproject.com/
[O2]: https://github.com/obsproject/obs-studio
[O3]: https://github.com/obsproject/obs-studio/blob/master/frontend/forms/OBSBasicSettings.ui
[O4]: https://github.com/obsproject/obs-studio/blob/master/frontend/settings/OBSBasicSettings.cpp
[O5]: https://github.com/obsproject/obs-studio/blob/master/plugins/obs-nvenc/nvenc.c
[O6]: https://github.com/obsproject/obs-studio/blob/master/libobs/media-io/audio-io.h
[N1]: https://www.nvidia.com/en-au/geforce/news/nvidia-app-download-and-features/
[N2]: https://www.nvidia.com/en-us/software/nvidia-app/faq/
[N3]: https://www.nvidia.com/en-us/software/nvidia-app/
[N4]: https://www.nvidia.com/en-us/software/nvidia-app/release-highlights/
[N5]: https://www.nvidia.com/en-us/drivers/nvidia-license/
[N6]: https://www.nvidia.com/en-au/geforce/news/nvidia-app-download-and-features/
[X1]: https://support.microsoft.com/en-us/accessibility/windows/use-a-screen-reader-to-record-your-screen-with-xbox-game-bar
[X2]: https://support.xbox.com/en-IE/help/games-apps/game-setup-and-play/adjust-capture-settings-windows-10
[ST1]: https://help.steampowered.com/en/faqs/view/23B7-49AD-4A28-9590
[ST2]: https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?appid=593110&count=400&maxlength=0
[ST3]: https://pcgamer.com/games/steam-game-recording-gets-4k-and-ultrawide-monitor-support-in-the-latest-beta-update
[ST4]: https://store.steampowered.com/subscriber_agreement/
[ST5]: https://tomsguide.com/gaming/pc-gaming/how-to-record-steam-games-and-make-your-videos-look-their-best
[P1]: https://outplayed.tv/premium
[P2]: https://outplayed.tv/download
[P3]: https://support.overwolf.com/support/solutions/articles/9000284626-outplayed-faq
[P4]: https://support.overwolf.com/support/solutions/articles/9000303860-outplayed-capture-modes
[P4a]: https://support.overwolf.com/support/solutions/articles/9000284652-outplayed-account-plans
[P4b]: https://support.overwolf.com/support/solutions/articles/9000284658-how-to-use-the-outplayed-video-editor
[P4c]: https://support.overwolf.com/support/solutions/articles/9000303862-how-to-remove-the-outplayed-watermark-from-clips
[P5]: https://support.outplayed.tv/support/solutions/articles/9000303949-audio-not-playing-when-viewed-outside-of-outplayed
[P6]: https://support.overwolf.com/support/solutions/articles/9000284628-outplayed-sharing-clips-faq
[P7]: https://www.overwolf.com/legal/terms/
[P8]: https://outplayed.tv/
[SS1]: https://steelseries.com/blog/how-to-record-gameplay-on-pc-881
[SS2]: https://support.steelseries.com/hc/en-us/articles/36824533321997-What-GG-features-work-on-Mac
[SS3]: https://support.steelseries.com/hc/en-us/articles/38840490424205
[SS4]: https://support.steelseries.com/hc/en-us/articles/43442485371917
[A1]: https://www.amd.com/en/resources/support-articles/faqs/DH3-023.html
[A3]: https://www.amd.com/en/legal/eula/amd-software-eula.html
[G1]: https://git.dec05eba.com/gpu-screen-recorder/about/
[G2]: https://git.dec05eba.com/gpu-screen-recorder-ui/about/
[G3]: https://flathub.org/en/apps/com.dec05eba.gpu_screen_recorder
[G4]: https://man.archlinux.org/man/gpu-screen-recorder.1.en
[G5]: https://git.dec05eba.com/gpu-screen-recorder-ui/about/
[B1]: https://www.lttlabs.com/articles/2026/08/24/your-screen-recorder-wants-to-steal-your-frames
[B2]: https://www.ascent.gg/blog/best-game-recorder-no-fps-drop
[B3]: https://www.pcworld.com/article/402801/game-bar-for-windows-10-review.html
[B4]: https://medal.tv/learn/low-cpu-game-recording
