<script lang="ts">
  import { untrack } from "svelte";
  import Icon from "../components/Icon.svelte";
  import Keys from "../components/Keys.svelte";
  import Logo from "../components/Logo.svelte";
  import { addMarker, clipSeconds, pauseRecording, saveClip, toggleRecording } from "../lib/actions";
  import { onMaximized, windowAction } from "../lib/bridge";
  import { clock, shortSpan } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { commandName, fromKeyboard, fromMouse } from "../lib/keys";
  import { nav } from "../lib/nav.svelte";
  import { app } from "../lib/state.svelte";
  import { tip } from "../lib/tip.svelte";
  import JobsButton from "./JobsButton.svelte";
  import Status from "./Status.svelte";

  let maximized = $state(false);
  onMaximized((now) => (maximized = now));

  const keysOf = (action: string) => app.settings.hotkeys.find((key) => key.action === action)?.keys ?? "";
  const clipKeys = $derived(keysOf("clip"));
  const recordKeys = $derived(keysOf("toggleRecording"));
  const seconds = $derived(clipSeconds());
  const recording = $derived(app.recording.stats?.recording ?? null);
  const paused = $derived(recording !== null && !!app.recording.stats?.paused);
  /** Recording by hand and nothing else, so that is the main thing to do. */
  const byHand = $derived(app.settings.mode === "manual" && !app.recording.active);

  // The caps on screen go down together with the real ones.
  let pressed = $state<string | null>(null);
  let release: ReturnType<typeof setTimeout> | undefined;
  function press(keys: string | null) {
    if (!keys || (keys !== clipKeys && keys !== recordKeys)) return;
    pressed = keys;
    clearTimeout(release);
    release = setTimeout(() => (pressed = null), 180);
  }

  // The button glows when a clip is saved, whoever asked for it: the button, the key or the game itself.
  let snaps = $state(0);
  let snapped = 0;
  function snap() {
    if (performance.now() - snapped < 1500) return;
    snapped = performance.now();
    snaps++;
  }
  let newest = Date.now();
  $effect(() => {
    const last = app.clips.find((clip) => clip.kind === "replay");
    if (!last || last.created <= newest) return;
    newest = last.created;
    untrack(snap);
  });
  function clip() {
    press(clipKeys);
    snap();
    saveClip();
  }
</script>

<svelte:window onkeydown={(event) => press(fromKeyboard(event))} onmousedown={(event) => press(fromMouse(event))} />

<header class={{ mac: app.platform === "macos" }} data-tauri-drag-region>
  <div class="logo" data-tauri-drag-region>{#key snaps}<Logo size={24} closing={snaps > 0} />{/key}</div>
  <div class="steps">
    <button class="btn icon bare" aria-label={t("shell.back")} disabled={!nav.canBack} {@attach tip(t("shell.back"), "Alt+ArrowLeft")} onclick={() => nav.back()}><span class="mirror"><Icon name="back" /></span></button>
    <button class="btn icon bare" aria-label={t("shell.forward")} disabled={!nav.canForward} {@attach tip(t("shell.forward"), "Alt+ArrowRight")} onclick={() => nav.forward()}><span class="mirror"><Icon name="forward" /></span></button>
  </div>

  <Status />

  <div class="keys" data-tour="keys">
    {#if !byHand}<button class="key clip" disabled={!app.recording.active} {@attach tip(seconds ? t("shell.clipHint", { length: shortSpan(seconds) }) : t("shell.clipAllHint"))} onclick={clip}>
      {#key snaps}{#if snaps}<i class="glow"></i>{/if}{/key}
      {#if clipKeys}<Keys keys={clipKeys} down={pressed === clipKeys} />{:else}<Icon name="clip" />{/if}
      <span class="name">{seconds ? t("shell.clip", { length: shortSpan(seconds) }) : t("shell.clipAll")}</span>
    </button>{/if}
    <div class={["record", { on: recording !== null, paused }]}>
    <button class={["key", { clip: byHand && recording === null }]} aria-label={recording === null ? t("shell.record") : `${t("shell.stop")}, ${clock(recording)}`} {@attach tip(recording === null ? t("shell.recordHint") : t("shell.stopHint"))} onclick={() => (press(recordKeys), toggleRecording())}>
      {#if recordKeys}<Keys keys={recordKeys} down={pressed === recordKeys} />{:else}<Icon name="recording" />{/if}
      <span class="name">{recording === null ? t("shell.record") : t("shell.stop")}</span>
      <span class="time num"><i></i>{recording === null ? "" : clock(recording)}</span>
    </button>
    {#if recording !== null}
      <button class="btn icon bare" aria-label={t(paused ? "shell.goOn" : "shell.pause")} aria-pressed={paused} {@attach tip(t(paused ? "shell.goOn" : "shell.pause"), keysOf("pauseRecording"))} onclick={() => void pauseRecording(!paused)}><Icon name={paused ? "play" : "pause"} size={17} /></button>
      <button class="btn icon bare mark" aria-label={t("shell.bookmark")} {@attach tip(t("shell.bookmark"), keysOf("bookmark"))} onclick={() => void addMarker()}><Icon name="marker" size={17} /></button>
    {/if}
    </div>
  </div>

  <div class="space" data-tauri-drag-region></div>

  <JobsButton />
  <button class="find" aria-label={t("shell.find")} data-tour="find" onclick={() => (app.finding = true)}>
    <Icon name="search" /><span class="name grow cut">{t("shell.find")}</span><span class="name"><Keys keys="{commandName()}+KeyK" small /></span>
  </button>

  {#if app.platform !== "macos"}
    <div class={["window", app.platform]}>
      <button aria-label={t("shell.minimize")} onclick={() => windowAction("minimize")}><Icon name="minimize" size={16} /></button>
      <button aria-label={maximized ? t("shell.restore") : t("shell.maximize")} onclick={() => windowAction("toggleMaximize")}><Icon name={maximized ? "restore" : "maximize"} size={16} /></button>
      <button class="close" aria-label={t("action.close")} onclick={() => windowAction("close")}><Icon name="close" size={16} /></button>
    </div>
  {/if}
</header>

<style>
  header {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .logo {
    display: grid;
    place-items: center;
    width: 60px;
    flex: none;
  }
  .logo :global(svg) {
    pointer-events: none;
  }
  /* Room for the system's own window buttons. */
  .mac {
    padding-inline: 74px 10px;
  }
  .mac .logo {
    width: 40px;
  }
  .steps {
    display: flex;
    flex: none;
    margin-inline-end: 4px;
  }
  .keys {
    display: flex;
    gap: 6px;
    flex: none;
    margin-inline-start: 8px;
  }
  .key {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 38px;
    padding: 0 10px;
    border-radius: var(--r1);
    font-weight: 600;
    white-space: nowrap;
    transition: background var(--quick);
  }
  .key:hover {
    background: var(--raised);
    --key: var(--hover);
  }
  .key:disabled {
    color: var(--faint);
    pointer-events: none;
  }
  /* The one button that everybody should find. */
  .clip {
    position: relative;
    padding-inline: 7px 13px;
    background: var(--accent);
    color: var(--on-accent);
    --edge: color-mix(in srgb, var(--on-accent) 24%, transparent);
    --key: color-mix(in srgb, var(--on-accent) 13%, transparent);
    --key-down: var(--on-accent);
    --key-ink: var(--accent);
  }
  .clip:hover {
    background: color-mix(in srgb, var(--accent), white 16%);
    --key: color-mix(in srgb, var(--on-accent) 13%, transparent);
  }
  .clip:active {
    transform: scale(0.98);
  }
  .clip:disabled {
    background: var(--accent-soft);
    color: var(--dim);
    --edge: color-mix(in srgb, var(--accent-line) 30%, transparent);
    --key: transparent;
  }
  .glow {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: 0 0 0 3px var(--accent), 0 0 26px 6px var(--accent);
    opacity: 0;
    pointer-events: none;
    animation: glow 0.75s var(--ease);
  }
  @keyframes glow {
    from {
      opacity: 0.9;
      transform: scale(0.97);
    }
    to {
      opacity: 0;
      transform: scale(1.1, 1.3);
    }
  }
  .record {
    display: flex;
    align-items: center;
    border-radius: var(--r1);
    transition: background var(--quick);
  }
  .on {
    padding-inline-end: 3px;
    background: color-mix(in srgb, var(--recording) 16%, var(--chrome));
  }
  .on .btn {
    width: 32px;
    height: 32px;
    color: var(--text);
  }
  .on .mark {
    color: var(--marker);
  }
  .on .key:hover,
  .on .btn:hover {
    background: color-mix(in srgb, var(--recording) 18%, transparent);
  }
  .paused .time {
    color: var(--dim);
  }
  .clip .time {
    color: inherit;
  }
  .time {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--recording);
  }
  .key:disabled .time {
    color: inherit;
  }
  .time i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: currentColor;
  }
  .on:not(.paused) .time i {
    animation: beat 1.6s ease-in-out infinite;
  }
  @keyframes beat {
    50% {
      opacity: 0.35;
    }
  }
  .space {
    flex: 1;
    align-self: stretch;
    min-width: 0;
  }
  .find {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 236px;
    height: var(--control);
    padding: 0 9px;
    border-radius: var(--r1);
    background: var(--card);
    color: var(--faint);
    white-space: nowrap;
    transition:
      background var(--quick),
      color var(--quick);
  }
  .find:hover {
    background: var(--raised);
    color: var(--dim);
  }
  .window {
    display: flex;
    flex: none;
    align-self: stretch;
    margin-inline-start: 8px;
  }
  .window button {
    display: grid;
    place-items: center;
    width: 46px;
    color: var(--dim);
    transition: background 0.08s;
  }
  .window button:hover {
    background: var(--raised);
    color: var(--text);
  }
  .window .close:hover {
    background: #c42b1c;
    color: #fff;
  }
  .window :focus-visible {
    outline-offset: -3px;
  }
  /* Round buttons, as on most Linux desktops. */
  .linux {
    align-items: center;
    gap: 6px;
    padding-inline-end: 10px;
  }
  .linux button {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--raised);
  }
  .linux button:hover {
    background: var(--hover);
  }

  @media (max-width: 1080px) {
    .find {
      width: auto;
      background: none;
    }
    .find .name {
      display: none;
    }
  }
  @media (max-width: 860px) {
    .key > .name {
      display: none;
    }
    .key {
      padding: 0 6px;
    }
    .window:not(.linux) button {
      width: 40px;
    }
    .logo {
      width: 50px;
    }
  }
</style>
