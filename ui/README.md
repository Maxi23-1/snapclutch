# The window

Svelte 5 with runes, Vite and TypeScript. `bun install`, then:

- `bun run dev` opens the interface in a browser with an invented library (`src/mock`). Options in the address choose
  a situation: `?clips=10000`, `?state=waiting|recording|paused|region|problem|off`, `?mode=manual`,
  `?disk=full|locked|gone|refused`, `?welcome`, `?theme=light`, `?seen=no`,
  `?tools=missing`, `?jobs`, `?slow`, `?update`, `?compact`, `?accent=4aa3ff`, `?platform=macos`.
- `bun run check`, `bun run test`, `bun run build`.

## Where things are

| | |
|---|---|
| `src/lib/api.ts` | The contract with the Rust side. Change both sides together. |
| `src/lib/bridge.ts` | `call`, `listen`, `address`, files and the window. Nothing else talks to Tauri. |
| `src/lib/state.svelte.ts` | `app`: what the Rust side told us. `saveSettings`, `attempt`, `toast`. |
| `src/lib/nav.svelte.ts` | `nav`: the page that is open, with a way back. |
| `src/lib/actions.ts` | What can be done with clips. Buttons, menus and keys all go through it. |
| `src/shell` | Title bar, rail, search, dialogs. In the first chunk or loaded when needed. |
| `src/library`, `src/clip`, `src/share`, `src/settings`, `src/views` | The pages. |
| `src/editor` | The video editor. `views/Editor.svelte` loads `editor/EditorPage.svelte` (no props) once `app.project` is set. Setting it to `null` goes back to the list of projects. |
| `src/image` | The picture editor. `sheet.ts` is the picture as data, `studio.svelte.ts` what is open and chosen, `compositor.ts` draws only what changed, `commands.ts` has every tool with its key. A picture opens with `editPicture(clip)` from `lib/actions.ts`. |
| `src/lib/marks.ts`, `src/lib/moments.ts` | Bookmarks, and single pictures out of a video. |
| `src/components` | Parts without knowledge of the app. |
| `src/mock` | The Rust side while developing. Never in a build. |

## The look

The picture is the brightest thing. Around it the surfaces are dark and plain, and colour says what something is or
that it is on. From dark to light: `--stage` lies under pictures, `--chrome` is the frame of the window, `--card` for
groups, clips and floating panels, `--raised` for buttons and fields, `--hover` for what the pointer is on.

- The accent is for what is on, chosen or the main thing to do: `--accent` fills buttons, with `--on-accent` on top.
  `--accent-fill` fills bars, sliders and switches, `--accent-line` is for lines and rings, `--accent-text` for words
  and icons, `--accent-soft` lies behind an entry that is chosen. All follow the colour that the user picks and stay
  readable in both themes.
- Kinds of things have a fixed colour, the same everywhere, for their icon, their marks or a soft tint. Never for a
  whole area, and never for something that is not of that kind.
  `--clip` (follows the accent), `--recording` red, `--marker` violet, `--shot` blue for screenshots, `--export` green
  blue for finished videos, `--import` pink for what came from elsewhere, `--star` for favourites. The sounds of a
  clip: `--game` green, `--mic` rose, `--system` blue, `--app` violet. `lib/colours.ts` has them with their icons, by
  the kind of a clip and by the role of a sound. On top of a picture put them into something with the class
  `on-picture`, which is dark in both themes.
- `.tile` is an icon on a soft square of its colour: `<span class="tile" style:--tint="var(--shot)">`.
- A game lends its colour to what belongs to it: `tintOf(id)` from `lib/tint.svelte.ts` answers with `--tint` and
  `--tint-ink` for `style`, made from its icon and fit for both themes. Mix it into a surface, at most a fifth.
- `Slider`, `Ticks` and `Wave` take the colour of a sound through `colour="--mic"`.
- Text: `--text`, `--dim` for what comes second, `--faint` for labels and numbers. Errors `--bad`, success `--good`.
- Corners `--r1` (buttons), `--r2` (pictures, cards), `--r3` (dialogs), all scaled by the user. Heights `--control`
  and `--row`, distance `--gap`, all smaller in the compact form.
- Movement: only `transform` and `opacity`, `--quick` or `--slow`, `--ease`. Keyframes `rise`, `appear`, `grow`,
  `spin`. The setting for animations and the system's wish for less motion are handled in `app.css`.
- Time is drawn as marks on a ruler: `Ticks` for progress and for the replay, the same marks in the player.
- `.num` for every number that changes or stands in a column. `.cut` shortens with dots. `.mirror` turns arrows round
  for languages that are read from the right. Use `inline-start` and `inline-end`, never left and right, except on
  timelines, which always run from left to right (`dir="ltr"`).
- The font is Inter, 14 px as the base. Headings are a little tighter, set in `app.css`.
- Icons: a grid of 20, lines of 1.6 with square ends, added to `Icon.svelte`.

Classes in `app.css`: `.btn` with `.main` `.bare` `.danger` `.icon` `.big`, `.field`, `.item`, `.label`, `.row`,
`.grow`, `.dim` `.faint` `.minor`, `.tile`, `.on-picture`.

Parts: `Toggle`, `Slider`, `Select`, `Segments`, `Num`, `Keys`, `Ticks`, `Modal`, `Popover`, `Empty`, `GameIcon`,
`Tour`, `Bookmarks` (the list with pictures) and `Moment` (one picture of a video), `tip()` for tooltips, `openMenu()` and `openContextMenu()`, `confirm()` and `askName()` for questions.

## Texts

Every text is in `src/i18n/en.json` and comes through `t()`, with a number through `tn()` and `_one` / `_other`. Write
like you would tell a friend: short, concrete, what it does for them. No "please", no "successfully", no exclamation
marks. Leave room: other languages are up to half longer. A marker in the code is a "bookmark" for people.
