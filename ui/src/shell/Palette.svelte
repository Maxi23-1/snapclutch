<script lang="ts">
  // Finds clips, pages, games, settings and actions by a few letters.
  import GameIcon from "../components/GameIcon.svelte";
  import Icon, { type IconName } from "../components/Icon.svelte";
  import Keys from "../components/Keys.svelte";
  import { addMarker, clipSeconds, importFiles, muteMic, openClip, pauseRecording, saveClip, setReplay, snip, snipVideo, takeScreenshot, toggleRecording } from "../lib/actions";
  import { clock, day, shortSpan } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { commandName } from "../lib/keys";
  import { find, NO_FILTER } from "../lib/library.svelte";
  import { nav } from "../lib/nav.svelte";
  import { pictureOf } from "../lib/pictures";
  import { sheets } from "../lib/sheets.svelte";
  import { app, saveSettings } from "../lib/state.svelte";
  import { SECTIONS, searchSettings } from "../settings/index";

  interface Hit {
    key: string;
    group: string;
    label: string;
    note?: string;
    icon?: IconName;
    colour?: string;
    game?: string;
    /** Address of a small picture. */
    image?: string;
    keys?: string;
    run: () => void;
  }

  let query = $state("");
  let at = $state(0);
  let list = $state<HTMLElement | null>(null);

  const keyOf = (action: string) => app.settings.hotkeys.find((key) => key.action === action)?.keys;

  const actions = $derived.by((): Hit[] => {
    const group = t("palette.actions");
    const now = app.recording;
    const seconds = clipSeconds();
    const command = commandName();
    return [
      ...(now.active
        ? [
            { key: "clip", group, label: seconds ? t("shell.clip", { length: shortSpan(seconds) }) : t("shell.clipAll"), icon: "clip" as const, colour: "--clip", keys: keyOf("clip"), run: () => void saveClip() },
          ]
        : []),
      ...(now.active || now.stats?.recording != null || app.settings.mode === "manual"
        ? [{ key: "record", group, label: now.stats?.recording == null ? t("palette.record") : t("palette.stop"), icon: "recording" as const, colour: "--recording", keys: keyOf("toggleRecording"), run: () => void toggleRecording() }]
        : []),
      ...(now.stats?.recording != null
        ? [
            { key: "pause", group, label: t(now.stats.paused ? "shell.goOn" : "shell.pause"), icon: "pause" as const, colour: "--recording", keys: keyOf("pauseRecording"), run: () => void pauseRecording(!now.stats!.paused) },
            { key: "bookmark", group, label: t("shell.bookmark"), icon: "marker" as const, colour: "--marker", keys: keyOf("bookmark"), run: () => void addMarker() },
          ]
        : []),
      { key: "screenshot", group, label: t("shell.screenshot"), icon: "screenshot", colour: "--shot", keys: keyOf("screenshot"), run: () => void takeScreenshot() },
      { key: "snip", group, label: t("shell.snip"), icon: "snip", colour: "--shot", keys: keyOf("snip"), run: () => void snip() },
      ...(now.stats?.recording == null ? [{ key: "snipVideo", group, label: t("hotkey.snipVideo"), icon: "snipVideo" as const, colour: "--recording", keys: keyOf("snipVideo"), run: () => void snipVideo() }] : []),
      { key: "canvas", group, label: t("palette.canvas"), icon: "brush", run: () => nav.go({ page: "image" }) },
      { key: "replay", group, label: now.active ? t("palette.replayOff") : t("palette.replayOn"), icon: "replay", run: () => void setReplay(!now.active) },
      { key: "mic", group, label: now.micMuted ? t("palette.micOn") : t("palette.micOff"), icon: now.micMuted ? "mic" : "micOff", run: () => void muteMic(!now.micMuted) },
      { key: "library", group, label: t("page.library"), icon: "library", keys: `${command}+Digit1`, run: () => nav.go({ page: "library", shelf: "all" }) },
      { key: "editor", group, label: t("page.editor"), icon: "editor", keys: `${command}+Digit2`, run: () => nav.go({ page: "editor" }) },
      { key: "image", group, label: t("page.image"), icon: "brush", keys: `${command}+Digit3`, run: () => nav.open("image") },
      { key: "games", group, label: t("page.games"), icon: "games", keys: `${command}+Digit4`, run: () => nav.go({ page: "games" }) },
      { key: "discover", group, label: t("page.discover"), icon: "discover", keys: `${command}+Digit5`, run: () => nav.go({ page: "discover" }) },
      { key: "settings", group, label: t("page.settings"), icon: "settings", keys: `${command}+Comma`, run: () => nav.go({ page: "settings" }) },
      { key: "import", group, label: t("library.import"), icon: "import", run: () => void importFiles() },
      { key: "theme", group, label: app.settings.theme === "light" ? t("palette.dark") : t("palette.light"), icon: "palette", run: () => saveSettings({ theme: app.settings.theme === "light" ? "dark" : "light" }) },
      { key: "keys", group, label: t("keys.title"), icon: "keyboard", keys: "?", run: () => (sheets.open = { type: "keys" }) },
    ];
  });

  /** What the open page can do. Too many to show them before somebody looks for one. */
  const own = $derived((app.commands?.() ?? []).flatMap(({ run, ...one }): Hit[] => (run ? [{ ...one, key: `own ${one.id}`, group: t("palette.here"), run }] : [])));

  const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

  const hits = $derived.by((): Hit[] => {
    const text = plain(query.trim());
    if (!text) {
      const recent = app.clips.filter((clip) => clip.trashed === null).slice(0, 4);
      return [...actions, ...recent.map((clip) => clipHit(clip, t("palette.recent")))];
    }
    const has = (label: string) => plain(label).includes(text);
    const clips = find(app.clips.filter((clip) => clip.trashed === null), { ...NO_FILTER, text }, (id) => app.gameById.get(id)?.name ?? "");
    return [
      ...own.filter((hit) => has(hit.label)).slice(0, 7),
      ...actions.filter((hit) => has(hit.label)).slice(0, 5),
      ...clips.slice(0, 6).map((clip) => clipHit(clip, t("palette.clips"))),
      ...app.games.filter((game) => has(game.name)).slice(0, 4).map((game) => ({ key: `game ${game.id}`, group: t("page.games"), label: game.name, game: game.id, run: () => nav.go({ page: "games", game: game.id }) })),
      ...searchSettings(query).slice(0, 7).map(({ id, section }) => ({
        key: `setting ${id}`,
        group: t("page.settings"),
        label: t(`set.${id}`),
        note: t(`section.${section}`),
        icon: SECTIONS.find((one) => one.id === section)!.icon,
        run: () => nav.go({ page: "settings", section, setting: id }),
      })),
    ];
  });

  const clipHit = (clip: (typeof app.clips)[number], group: string): Hit => ({
    key: `clip ${clip.id}`,
    group,
    label: clip.title,
    note: [day(clip.created), clip.kind === "screenshot" ? null : clock(clip.duration)].filter(Boolean).join(" · "),
    image: pictureOf(clip),
    run: () => openClip(clip.id),
  });

  $effect(() => {
    void query;
    at = 0;
  });
  $effect(() => {
    list?.querySelector(`#hit-${at}`)?.scrollIntoView({ block: "nearest" });
  });

  const close = () => (app.finding = false);
  function run(hit: Hit | undefined) {
    if (!hit) return;
    close();
    hit.run();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown") at = (at + 1) % hits.length;
    else if (event.key === "ArrowUp") at = (at - 1 + hits.length) % hits.length;
    else if (event.key === "Enter") run(hits[at]);
    else if ((event.ctrlKey || event.metaKey) && event.code === "KeyK") close();
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<dialog aria-label={t("shell.find")} {@attach (node) => node.showModal()} oncancel={(event) => (event.preventDefault(), close())} onmousedown={(event) => event.target === event.currentTarget && close()} {onkeydown}>
  <label>
    <Icon name="search" size={20} />
    <!-- svelte-ignore a11y_autofocus -->
    <input autofocus bind:value={query} placeholder={t("palette.placeholder")} aria-label={t("palette.placeholder")} spellcheck="false" role="combobox" aria-expanded="true" aria-controls="hits" aria-activedescendant="hit-{at}" />
  </label>
  <div class="list" id="hits" role="listbox" aria-label={t("shell.find")} bind:this={list}>
    {#each hits as hit, index (hit.key)}
      {#if hit.group !== hits[index - 1]?.group}<div class="label" role="presentation">{hit.group}</div>{/if}
      <!-- The keyboard stays in the field. -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div id="hit-{index}" class="hit" role="option" tabindex="-1" aria-selected={index === at} style:--sign={hit.colour && `var(${hit.colour})`} onpointermove={() => (at = index)} onclick={() => run(hit)}>
        {#if hit.image}<img src={hit.image} alt="" />
        {:else if hit.game}<GameIcon id={hit.game} size={20} />
        {:else if hit.icon}<Icon name={hit.icon} />{/if}
        <span class="grow cut">{hit.label}</span>
        {#if hit.note}<span class="faint minor">{hit.note}</span>{/if}
        {#if hit.keys}<Keys keys={hit.keys} small />{/if}
      </div>
    {:else}
      <p class="dim">{t("palette.nothing", { query })}</p>
    {/each}
  </div>
</dialog>

<style>
  dialog {
    width: min(600px, calc(100vw - 32px));
    margin-top: min(14vh, 120px);
    padding: 0;
    border: 0;
    outline: none;
    border-radius: var(--r3);
    background: var(--card);
    color: var(--text);
    box-shadow: var(--shadow), 0 0 0 1px var(--line);
    overflow: hidden;
    animation: rise var(--quick) var(--ease);
  }
  dialog::backdrop {
    background: var(--shade);
    animation: appear var(--quick);
  }
  label {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 18px;
    border-bottom: 1px solid var(--line);
    color: var(--faint);
  }
  input {
    flex: 1;
    height: 54px;
    border: 0;
    background: none;
    outline: none;
    color: var(--text);
    font-size: 15px;
    user-select: text;
    -webkit-user-select: text;
  }
  input::placeholder {
    color: var(--faint);
    opacity: 1;
  }
  .list {
    max-height: min(440px, calc(100vh - 240px));
    padding: 6px;
    overflow-y: auto;
  }
  .label {
    padding: 10px 12px 5px;
  }
  .hit {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 38px;
    padding: 4px 12px;
    border-radius: var(--r1);
    font-weight: 500;
  }
  .hit > :global(svg) {
    color: var(--sign, var(--dim));
  }
  .hit[aria-selected="true"] {
    background: var(--accent-soft);
    --sign: var(--accent-text);
  }
  img {
    width: 48px;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    border-radius: 4px;
  }
  p {
    padding: 18px 12px 22px;
  }
</style>
