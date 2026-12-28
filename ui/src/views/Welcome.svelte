<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import Logo from "../components/Logo.svelte";
  import Segments from "../components/Segments.svelte";
  import Select from "../components/Select.svelte";
  import Shortcut from "../components/Shortcut.svelte";
  import Ticks from "../components/Ticks.svelte";
  import Toggle from "../components/Toggle.svelte";
  import { KINDS, TRACKS } from "../lib/colours";
  import type { Action, AudioRole, AudioTrackConfig, Commands, Hardware, LibraryClip, Quality, RecordSettings, Storage } from "../lib/api";
  import { address, call, windowAction } from "../lib/bridge";
  import { chooseFolder } from "../lib/folder";
  import { bytes, codecName, encoderName, pictureName, shortSpan, span } from "../lib/format";
  import { maybe, number, t, tn } from "../lib/i18n.svelte";
  import { nav } from "../lib/nav.svelte";
  import { roomFor, troubleOf } from "../lib/room";
  import { app, attempt, describe, flushSettings, saveSettings } from "../lib/state.svelte";
  import FolderNote from "../settings/FolderNote.svelte";
  import ModeChoice from "../settings/ModeChoice.svelte";
  import Options from "../settings/Options.svelte";
  import { sizeOf } from "../settings/choices";
  import Demo from "../welcome/Demo.svelte";

  const STEPS = 7;
  const FOLDER = 5;
  let step = $state(0);
  let heading = $state<HTMLElement | null>(null);

  const record = $derived(app.settings.record);
  const setRecord = (change: Partial<RecordSettings>) => saveSettings({ record: { ...record, ...change } });

  function finish() {
    saveSettings({ welcomed: true });
    flushSettings();
    nav.go({ page: "library", shelf: "all" });
  }
  function go(to: number) {
    if (to >= STEPS) return finish();
    step = to;
    // Screen readers go on reading at the new title.
    setTimeout(() => heading?.focus());
  }

  // The computer. The test starts at once, so that it is often done before anybody gets there.
  let hardware = $state.raw<Hardware | null>(null);
  let found = $state.raw<Commands["recommend"][1] | null>(null);
  const quality = $derived(record.quality === "custom" ? "balanced" : record.quality);

  async function choose(quality: Quality) {
    const answer = await attempt(call("recommend", { quality }));
    if (!answer) return;
    found = answer;
    const { height, fps, bitrate, codec, encoder } = answer.record;
    setRecord({ automatic: true, quality, height, fps, bitrate, codec, encoder });
  }

  let devices = $state.raw<Commands["audio_devices"][1]>({ inputs: [], programs: [] });
  let storage = $state.raw<Storage | null>(null);
  onMount(() => {
    attempt(call("hardware", { test: true })).then(async (answer) => {
      await choose(quality);
      hardware = answer ?? null;
    });
    call("audio_devices").then((all) => (devices = all)).catch(() => {});
    call("storage").then((now) => (storage = now)).catch(() => {});
  });

  // The key ----------------------------------------------------------------------------------------------
  const clipKey = $derived(app.settings.hotkeys.findIndex((key) => key.action === "clip"));
  const hotkey = $derived(app.settings.hotkeys[clipKey]);
  const byHand = $derived(app.settings.mode === "manual");
  const keysOf = (action: Action) => app.settings.hotkeys.find((key) => key.action === action)?.keys ?? "";
  function setAction(action: Action, keys: string) {
    const at = app.settings.hotkeys.findIndex((key) => key.action === action);
    if (keys) saveSettings({ hotkeys: at < 0 ? [...app.settings.hotkeys, { action, keys, gesture: "tap", seconds: null }] : app.settings.hotkeys.with(at, { ...app.settings.hotkeys[at], keys }) });
  }
  const LENGTHS = [15, 30, 60, 120, 300];
  function setKey(keys: string) {
    if (!keys) return;
    if (clipKey < 0) saveSettings({ hotkeys: [{ action: "clip", keys, gesture: "tap", seconds: 30 }, ...app.settings.hotkeys] });
    else saveSettings({ hotkeys: app.settings.hotkeys.with(clipKey, { ...hotkey, keys }) });
  }
  function setLength(seconds: number) {
    if (clipKey >= 0) saveSettings({ hotkeys: app.settings.hotkeys.with(clipKey, { ...hotkey, seconds }) });
    // The replay must reach at least that far.
    if (record.replaySeconds < seconds) setRecord({ replaySeconds: seconds });
  }

  // Sound ------------------------------------------------------------------------------------------------
  const track = (role: AudioRole) => record.audio.find((one) => one.role === role);
  const setTrack = (role: AudioRole, change: Partial<AudioTrackConfig>) => setRecord({ audio: record.audio.map((one) => (one.role === role ? { ...one, ...change } : one)) });
  const microphones = $derived([{ value: null as string | null, label: t("sound.defaultMic") }, ...devices.inputs.map((input) => ({ value: input.id, label: input.name }))]);
  $effect(() => {
    if (step !== 4) return;
    call("watch_levels", { on: true }).catch(() => {});
    return () => call("watch_levels", { on: false }).catch(() => {});
  });

  // Files and the test -------------------------------------------------------------------------------------
  const seconds = $derived(hotkey?.seconds ?? 30);
  /** How long a recording could be that fills the disk. */
  const room = $derived(storage ? roomFor(storage.freeBytes, record) : 0);
  const hours = $derived(room < 3600 ? span(Math.floor(room / 60) * 60) : tn("time.hours", Math.floor(room / 3600)));
  const badFolder = $derived(storage && troubleOf(storage, record));
  /** The usual settings do not help if nothing can be saved, so that is shown first. */
  const skip = () => (badFolder ? go(FOLDER) : finish());
  let refused = $state.raw<Awaited<ReturnType<typeof chooseFolder>>>(null);
  async function pick() {
    refused = await chooseFolder();
    storage = (await attempt(call("storage"))) ?? storage;
  }

  const TEST = 4;
  let left = $state<number | null>(null);
  let made = $state.raw<LibraryClip | null>(null);
  let trouble = $state<string | null>(null);
  async function test() {
    made = trouble = null;
    flushSettings();
    const mode = app.settings.mode;
    try {
      if (!app.recording.active) await call("set_replay", { on: true });
      for (left = TEST; left > 0; left--) await new Promise((done) => setTimeout(done, 1000));
      made = await call("save_clip", { seconds: TEST });
    } catch (error) {
      trouble = describe(error);
    }
    left = null;
    // Back to waiting for a game, as it will be from now on.
    if (mode === "manual" || (mode === "games" && !app.recording.game)) call("set_replay", { on: false }).catch(() => {});
  }
</script>

{#snippet switched(role: "mic" | "system", title: string, text: string)}
  {const one = $derived(track(role))}
  <div class="line">
    <span class="tile" style:--tint="var({TRACKS[role].colour})"><Icon name={TRACKS[role].icon} /></span>
    <div class="grow"><h3>{title}</h3><p class="dim minor">{text}</p></div>
    <Toggle on={one?.enabled ?? false} label={title} onchange={(enabled) => setTrack(role, { enabled })} />
    {#if role === "mic" && one?.enabled}
      <div class="mic"><Select value={one.device} options={microphones} label={t("set.micDevice")} onchange={(device) => setTrack("mic", { device })} /><div class="grow"><Ticks value={app.levels.mic ?? 0} height={12} colour={TRACKS[role].colour} label={t("sound.level", { name: title })} /></div></div>
    {/if}
  </div>
{/snippet}

<div class="welcome">
  <header class={{ mac: app.platform === "macos" }} data-tauri-drag-region>
    <Logo size={24} closing /><strong data-tauri-drag-region>Snapclutch</strong>
    <span class="grow" data-tauri-drag-region></span>
    {#if app.platform !== "macos"}
      <button class="btn icon bare" aria-label={t("shell.minimize")} onclick={() => windowAction("minimize")}><Icon name="minimize" size={16} /></button>
      <button class="btn icon bare" aria-label={t("action.close")} onclick={() => windowAction("close")}><Icon name="close" size={16} /></button>
    {/if}
  </header>

  <main>
    {#key step}
      <div class="step">
        {#if step === 0}
          <h1 bind:this={heading} tabindex="-1">{t("welcome.hello")}</h1>
          <p class="lead">{t("welcome.helloText")}</p>
          <Demo />
        {:else if step === 1}
          <h1 bind:this={heading} tabindex="-1">{hardware ? t("welcome.computer") : t("welcome.computerWait")}</h1>
          <p class="lead">{hardware ? t("welcome.computerText") : t("welcome.computerWaitText")}</p>
          <div class="box">
            {#if hardware && found}
              <div class="found num">
                <strong>{pictureName(found.record.height, found.record.fps)}</strong>
                <span>{[codecName(found.record.codec), found.record.encoder && encoderName(found.record.encoder), t("unit.mbit", { n: Math.round(found.record.bitrate / 1000) })].filter(Boolean).join(" · ")}</span>
                <span class="dim">{[hardware.gpus[0]?.name, hardware.cpu, bytes(hardware.memory * 1024 * 1024)].filter(Boolean).join(" · ")}</span>
              </div>
              <Options value={quality} label={t("set.quality")} options={(["light", "balanced", "high", "ultra"] as const).map((value) => ({ value, title: t(`picture.${value}`), text: t(`picture.${value}Text`) }))} onchange={choose} />
              <ul>{#each found.reasons as reason (reason)}<li class="dim"><Icon name="check" size={15} />{maybe(`reason.${reason}`, reason)}</li>{/each}</ul>
            {:else}
              <div class="wait"><Ticks value={null} height={16} label={t("welcome.computerWait")} /></div>
            {/if}
          </div>
        {:else if step === 2}
          <h1 bind:this={heading} tabindex="-1">{t("welcome.mode")}</h1>
          <p class="lead">{t("welcome.modeText")}</p>
          <div class="box"><ModeChoice mode={app.settings.mode} onchange={(mode) => saveSettings({ mode })} /></div>
        {:else if step === 3 && byHand}
          <h1 bind:this={heading} tabindex="-1">{t("welcome.recordKey")}</h1>
          <p class="lead">{t("welcome.keyText")}</p>
          <div class="box pair even">
            <div><h3 class="label">{t("hotkey.toggleRecording")}</h3><Shortcut keys={keysOf("toggleRecording")} label={t("hotkey.toggleRecording")} big onchange={(keys) => setAction("toggleRecording", keys)} /></div>
            <div><h3 class="label">{t("hotkey.bookmark")}</h3><Shortcut keys={keysOf("bookmark")} label={t("hotkey.bookmark")} big onchange={(keys) => setAction("bookmark", keys)} /><p class="dim minor">{t("hotkey.bookmarkText")}</p></div>
          </div>
        {:else if step === 3}
          <h1 bind:this={heading} tabindex="-1">{t("welcome.key")}</h1>
          <p class="lead">{t("welcome.keyText")}</p>
          <div class="box pair">
            <div><h3 class="label">{t("welcome.keyLabel")}</h3><Shortcut keys={hotkey?.keys ?? ""} label={t("welcome.keyLabel")} big onchange={setKey} /></div>
            <div><h3 class="label">{t("welcome.lengthLabel")}</h3><Segments value={seconds} label={t("welcome.lengthLabel")} options={LENGTHS.map((value) => ({ value, label: shortSpan(value) }))} onchange={setLength} />
              <p class="dim minor">{t("quality.clipSize", { length: span(seconds), size: bytes(sizeOf(record, seconds)) })}</p></div>
          </div>
        {:else if step === 4}
          <h1 bind:this={heading} tabindex="-1">{t("welcome.sound")}</h1>
          <p class="lead">{t("welcome.soundText")}</p>
          <div class="box lines">
            {@render switched("mic", t("welcome.mic"), t("welcome.micText"))}
            {@render switched("system", t("welcome.system"), t("welcome.systemText"))}
            <div class="line">
              <span class="tile"><Icon name="bell" /></span>
              <div class="grow"><h3>{t("welcome.confirm")}</h3><p class="dim minor">{t("welcome.confirmText")}</p></div>
              <Toggle on={app.settings.sound} label={t("welcome.confirm")} onchange={(sound) => saveSettings({ sound })} />
            </div>
          </div>
        {:else if step === FOLDER}
          <h1 bind:this={heading} tabindex="-1">{t("welcome.folder")}</h1>
          <p class="lead">{t("welcome.folderText")}</p>
          <div class="box">
            <ul class="kinds">
              {#each [["replay", "welcome.clips"], ["recording", "shelf.recordings"], ["screenshot", "shelf.screenshots"]] as const as [kind, name] (kind)}<li><span class="tile" style:--tint="var({KINDS[kind].colour})"><Icon name={KINDS[kind].icon} /></span>{t(name)}</li>{/each}
            </ul>
            <div class="folder">
              <Icon name="folder" size={24} />
              <strong class="grow" dir="ltr">{app.settings.clipsFolder ?? storage?.folder ?? ""}</strong>
              <button class={["btn", { main: badFolder }]} onclick={pick}>{t("folder.choose")}</button>
            </div>
            {#if storage?.totalBytes}
              <div class="disk num">
                <div class="used"><i style:width="{(1 - storage.freeBytes / storage.totalBytes) * 100}%"></i></div>
                <p><strong>{t("folder.free", { free: bytes(storage.freeBytes), total: bytes(storage.totalBytes) })}</strong> <span class="dim">{byHand ? t("folder.roomHand", { time: hours }) : t("folder.room", { count: number(Math.floor(room / seconds)), length: span(seconds), time: hours })}</span></p>
              </div>
            {/if}
            <FolderNote {storage} {refused} />
          </div>
        {:else}
          <h1 bind:this={heading} tabindex="-1">{t("welcome.last")}</h1>
          <p class="lead">{t("welcome.lastText")}</p>
          <div class="box lines">
            <div class="line test">
              {#if made}
                <!-- svelte-ignore a11y_media_has_caption -->
                <video src={address(`clip/${made.id}`)} poster={address(`clip-thumb/${made.id}`)} autoplay muted loop playsinline></video>
              {:else}<span class="tile"><Icon name="clip" /></span>{/if}
              <div class="grow">
                <h3>{made ? t("welcome.testDone") : t("welcome.test")}</h3>
                {#if trouble}<p class="bad minor">{trouble}</p>
                {:else if left !== null}<Ticks value={1 - left / TEST} height={10} label={t("welcome.testing", { n: left })} alive />
                {:else if !made}<p class="dim minor">{t("welcome.testText")}</p>{/if}
              </div>
              <button class="btn" disabled={left !== null} onclick={test}>{left !== null ? t("welcome.testing", { n: left }) : made || trouble ? t("welcome.testAgain") : t("welcome.test")}</button>
            </div>
            <div class="line">
              <span class="tile"><Icon name="power" /></span>
              <div class="grow"><h3>{t("welcome.startLabel")}</h3><p class="dim minor">{t(byHand ? "welcome.startTextHand" : "welcome.startText")}</p></div>
              <Toggle on={app.settings.startWithSystem} label={t("welcome.startLabel")} onchange={(startWithSystem) => saveSettings({ startWithSystem })} />
            </div>
          </div>
        {/if}
      </div>
    {/key}
  </main>

  <footer>
    <div class="where" role="img" aria-label={t("welcome.step", { step: step + 1, total: STEPS })}><Ticks value={(step + 1) / STEPS} height={10} /></div>
    <span class="grow"></span>
    {#if step === 0}<button class="btn bare" onclick={skip}>{t("welcome.skip")}</button>
    {:else}<button class="btn bare" onclick={() => go(step - 1)}>{t("action.back")}</button>{/if}
    <button class="btn main big" onclick={() => go(step + 1)}>{step === 0 ? t("welcome.begin") : step === STEPS - 1 ? t("welcome.finish") : t("action.next")}</button>
  </footer>
</div>

<style>
  .welcome {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: radial-gradient(900px 520px at 50% -140px, color-mix(in srgb, var(--accent) 17%, transparent), transparent);
  }
  header {
    display: flex;
    align-items: center;
    gap: 11px;
    flex: none;
    height: 54px;
    padding: 0 12px 0 20px;
  }
  .mac {
    padding-inline-start: 84px;
  }
  header strong {
    font-size: 15px;
    font-weight: 660;
  }
  main {
    flex: 1;
    min-height: 0;
    display: flex;
    padding: 12px 24px;
    overflow-y: auto;
  }
  .step {
    width: min(640px, 100%);
    /* The title stays where it is from step to step. */
    margin: clamp(0px, 16vh - 44px, 150px) auto auto;
    animation: rise var(--slow) var(--ease);
  }
  h1 {
    font-size: 30px;
    outline: none;
  }
  .lead {
    max-width: 54ch;
    margin: 10px 0 26px;
    color: var(--dim);
    font-size: 15px;
    text-wrap: pretty;
  }
  .box {
    display: grid;
    gap: 18px;
    padding: 22px;
    border-radius: var(--r3);
    background: var(--stage);
  }
  .found {
    display: grid;
    gap: 2px;
  }
  .found strong {
    color: var(--accent-text);
    font-size: 24px;
    line-height: 1.2;
  }
  ul {
    display: grid;
    gap: 5px;
  }
  li {
    display: flex;
    align-items: baseline;
    gap: 10px;
  }
  li :global(svg) {
    color: var(--good);
    position: relative;
    top: 2px;
  }
  .wait {
    display: grid;
    align-items: center;
    height: 210px;
  }
  .pair {
    grid-template-columns: minmax(180px, 1fr) auto;
    gap: 24px 32px;
  }
  .even {
    grid-template-columns: 1fr 1fr;
  }
  .pair > div {
    display: grid;
    gap: 9px;
    align-content: start;
    justify-items: start;
  }
  .pair :global(.shortcut) {
    width: 100%;
  }
  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 26px;
  }
  .kinds li {
    align-items: center;
    font-weight: 600;
  }
  .kinds li :global(svg) {
    position: static;
    color: inherit;
  }
  .folder {
    display: flex;
    align-items: center;
    gap: 13px;
    padding: 12px 12px 12px 16px;
    border-radius: var(--r2);
    background: var(--card);
    box-shadow: inset 0 0 0 1px var(--edge);
  }
  .folder > :global(svg) {
    flex: none;
    color: var(--accent-text);
  }
  /* The whole path matters here, so it wraps instead of being cut. */
  .folder strong {
    min-width: 0;
    font-size: 15px;
    font-weight: 620;
    overflow-wrap: anywhere;
  }
  .disk {
    display: grid;
    gap: 9px;
  }
  .used {
    height: 8px;
    border-radius: 3px;
    background: var(--raised);
    overflow: hidden;
  }
  .used i {
    display: block;
    height: 100%;
    min-width: 2px;
    background: var(--accent-fill);
  }
  .lines {
    gap: 0;
    padding-block: 6px;
  }
  .line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px 16px;
    padding: 16px 0;
  }
  .line + .line {
    border-top: 1px solid var(--line);
  }
  .line > .grow {
    flex-basis: 200px;
  }
  .mic {
    display: flex;
    align-items: center;
    gap: 18px;
    flex-basis: 100%;
  }
  .mic > :global(button) {
    width: 260px;
  }
  video {
    width: 148px;
    aspect-ratio: 16 / 9;
    border-radius: var(--r1);
    background: var(--card);
    animation: grow var(--slow) var(--ease);
  }
  footer {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: none;
    padding: 14px 24px 22px;
  }
  .where {
    width: 120px;
  }
  @media (max-height: 640px) {
    h1 {
      font-size: 24px;
    }
    .lead {
      margin: 6px 0 14px;
      font-size: 14px;
    }
    .box {
      padding: 16px;
      gap: 12px;
    }
    .lines {
      padding-block: 2px;
    }
    .line {
      padding: 11px 0;
    }
    footer {
      padding-block: 8px 14px;
    }
  }
</style>
