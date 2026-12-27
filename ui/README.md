# The window

Svelte 5 with runes, Vite and TypeScript. `bun install`, then:

- `bun run dev` opens the interface in a browser with an invented library (`src/mock`). Options in the address choose
  a situation: `?clips=10000`, `?state=waiting|recording|problem|off`, `?welcome`, `?theme=light`, `?seen=no`,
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
| `src/components` | Parts without knowledge of the app. |
| `src/mock` | The Rust side while developing. Never in a build. |

## The look

The picture is what counts, so everything around it is grey and quiet. From dark to light: `--stage` lies under
pictures, `--chrome` is the frame of the window, `--card` for groups and floating panels, `--raised` for buttons and
fields, `--hover` for what the pointer is on.

- `--accent` means one of four things: recording, the main action, the playhead, what is selected. Nothing else.
  As text use `--accent-text`, as a line or ring `--accent-line`, on top of it `--on-accent`. They follow whatever
  colour the user picks and stay readable in both themes.
- Text: `--text`, `--dim` for what comes second, `--faint` for labels and numbers. Errors `--bad`, success `--good`.
- Corners `--r1` (buttons), `--r2` (pictures, cards), `--r3` (dialogs), all scaled by the user. Heights `--control`
  and `--row`, distance `--gap`, all smaller in the compact form.
- Movement: only `transform` and `opacity`, `--quick` or `--slow`, `--ease`. Keyframes `rise`, `appear`, `grow`,
  `spin`. The setting for animations and the system's wish for less motion are handled in `app.css`.
- Time is drawn as marks on a ruler: `Ticks` for progress and for the replay, the same marks in the player.
- `.num` for every number that changes or stands in a column. `.cut` shortens with dots. `.mirror` turns arrows round
  for languages that are read from the right. Use `inline-start` and `inline-end`, never left and right, except on
  timelines, which always run from left to right (`dir="ltr"`).
- Icons: a grid of 20, lines of 1.6 with square ends, added to `Icon.svelte`.

Classes in `app.css`: `.btn` with `.main` `.bare` `.danger` `.icon` `.big`, `.field`, `.item`, `.label`, `.row`,
`.grow`, `.dim` `.faint` `.minor`.

Parts: `Toggle`, `Slider`, `Select`, `Segments`, `Num`, `Keys`, `Ticks`, `Modal`, `Popover`, `Empty`, `GameIcon`,
`Tour`, `tip()` for tooltips, `openMenu()` and `openContextMenu()`, `confirm()` and `askName()` for questions.

## Texts

Every text is in `src/i18n/en.json` and comes through `t()`, with a number through `tn()` and `_one` / `_other`. Write
like you would tell a friend: short, concrete, what it does for them. No "please", no "successfully", no exclamation
marks. Leave room: other languages are up to half longer.
