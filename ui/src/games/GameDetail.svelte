<script lang="ts">
  import type { Snippet } from "svelte";
  import GameIcon from "../components/GameIcon.svelte";
  import Icon from "../components/Icon.svelte";
  import Num from "../components/Num.svelte";
  import Segments from "../components/Segments.svelte";
  import Select from "../components/Select.svelte";
  import Slider from "../components/Slider.svelte";
  import Toggle from "../components/Toggle.svelte";
  import { openClip } from "../lib/actions";
  import type { AudioTrackConfig, GameInfo, Quality, RecordSettings } from "../lib/api";
  import { address, call, pickFiles } from "../lib/bridge";
  import { TRACKS } from "../lib/colours";
  import { ago, bytes, clock, percent, pictureName, span } from "../lib/format";
  import { maybe, t, tn } from "../lib/i18n.svelte";
  import { library, NO_FILTER } from "../lib/library.svelte";
  import { nav } from "../lib/nav.svelte";
  import { confirm } from "../lib/sheets.svelte";
  import { app, attempt, saveGame } from "../lib/state.svelte";
  import { tintOf } from "../lib/tint.svelte";
  import Card from "../settings/Card.svelte";
  import { differs, fpsOptions, heightOptions, lengthOptions, PARTS, sizeOf, type Part } from "../settings/choices";

  let { game }: { game: GameInfo } = $props();

  const general = $derived(app.settings.record);
  const record = $derived(game.record ?? general);
  const clips = $derived(app.clips.filter((clip) => clip.game === game.id && clip.trashed === null).slice(0, 6));
  const own = (part: Part) => differs(game.record, general, PARTS[part]);

  /** A game without any difference left follows the general settings again. */
  function change(what: Partial<RecordSettings>) {
    const next = { ...record, ...what };
    saveGame(game, { record: differs(next, general, Object.values(PARTS).flat()) ? next : null });
  }
  const reset = (part: Part) => change(Object.fromEntries(PARTS[part].map((key) => [key, general[key]])));

  async function setQuality(quality: Quality) {
    if (quality === "custom") return change({ automatic: false, quality });
    const found = await attempt(call("recommend", { quality }));
    if (!found) return;
    const { height, fps, bitrate, codec, encoder } = found.record;
    change({ automatic: true, quality, height, fps, bitrate, codec, encoder });
  }
  const setTrack = (role: AudioTrackConfig["role"], what: Partial<AudioTrackConfig>) => change({ audio: record.audio.map((track) => (track.role === role ? { ...track, ...what } : track)) });

  const flipEvent = (event: string, on: boolean) => saveGame(game, { events: on ? [...game.events, event] : game.events.filter((one) => one !== event) });

  async function addFile() {
    const [path] = await pickFiles();
    const file = path?.split(/[\\/]/).at(-1)?.toLowerCase();
    if (file && !game.programs.includes(file)) saveGame(game, { programs: [...game.programs, file] });
  }

  async function forget() {
    if (!(await confirm({ title: t("game.forgetTitle", { name: game.name }), text: t("game.forgetText"), action: t("action.remove"), danger: true }))) return;
    if ((await attempt(call("forget_game", { id: game.id }).then(() => true))) === true) nav.replace({ page: "games" });
  }

  function showAll() {
    library.filter = { ...NO_FILTER, games: [game.id] };
    nav.go({ page: "library", shelf: "all" });
  }
</script>

{#snippet line(part: Part, title: string, about: string, control: Snippet, more?: Snippet)}
  <div class="line">
    <div class="words">
      <h3>{title}</h3>
      <p class="minor dim">{about}</p>
      {#if own(part)}<p class="minor own"><span>{t("game.different")}</span><button onclick={() => reset(part)}>{t("action.reset")}</button></p>
      {:else}<p class="minor faint">{t("game.follows")}</p>{/if}
    </div>
    <div class="control">{@render control()}</div>
    {#if more}<div class="more">{@render more()}</div>{/if}
  </div>
{/snippet}

{#snippet quality()}
  <Segments value={record.quality} label={t("set.quality")} options={(["light", "balanced", "high", "ultra", "custom"] as const).map((value) => ({ value, label: t(`picture.${value}`) }))} onchange={setQuality} />
{/snippet}
{#snippet numbers()}
  <div class="row">
    <div class="narrow"><Select value={record.height} options={heightOptions()} label={t("set.height")} onchange={(height) => change({ height })} /></div>
    <div class="narrow"><Select value={record.fps} options={fpsOptions()} label={t("set.fps")} onchange={(fps) => change({ fps })} /></div>
    <Num value={record.bitrate / 1000} min={1} max={200} unit="Mbit/s" label={t("set.bitrate")} width={128} onchange={(value) => change({ bitrate: value * 1000 })} />
  </div>
{/snippet}
{#snippet length()}<div class="medium"><Select value={record.replaySeconds} options={lengthOptions(record.replaySeconds)} label={t("set.replaySeconds")} onchange={(replaySeconds) => change({ replaySeconds })} /></div>{/snippet}
{#snippet pointer()}<Toggle on={record.cursor} label={t("set.cursor")} onchange={(cursor) => change({ cursor })} />{/snippet}
{#snippet nothing()}{/snippet}
{#snippet tracks()}
  <ul class="tracks">
    {#each record.audio as track (track.role)}
      <li>
        <Toggle on={track.enabled} label={t(`track.${track.role}`)} onchange={(enabled) => setTrack(track.role, { enabled })} />
        <span class="role" style:color="var({TRACKS[track.role].colour})"><Icon name={TRACKS[track.role].icon} /></span>
        <span class="grow">{t(`track.${track.role}`)}</span>
        <div class="volume"><Slider value={track.volume} colour={TRACKS[track.role].colour} max={2} step={0.05} reset={1} disabled={!track.enabled} label={t("sound.volume", { name: t(`track.${track.role}`) })} text={percent(track.volume)} oninput={(volume) => setTrack(track.role, { volume })} /></div>
        <span class="num minor dim value">{percent(track.volume)}</span>
      </li>
    {/each}
  </ul>
{/snippet}

<div class="page" style={tintOf(game.id)}>
  <header>
    <button class="btn icon bare back" aria-label={t("shell.back")} onclick={() => nav.go({ page: "games" })}><span class="mirror"><Icon name="back" /></span></button>
    <GameIcon id={game.id} size={56} />
    <div class="grow">
      <h1>{game.name}</h1>
      <p class="dim">{#if game.running}<span class="running">{t("game.playing")}</span>{" · "}{/if}{tn("library.count", game.clips)}{game.lastPlayed ? ` · ${t("game.lastPlayed", { when: ago(game.lastPlayed) })}` : ""}</p>
    </div>
    <label class="record"><span>{t("game.record")}</span><Toggle on={!game.ignored} label={t("game.record")} onchange={(on) => saveGame(game, { ignored: !on })} /></label>
  </header>

  {#if clips.length}
    <section>
      <div class="head"><h2 class="grow">{t("game.recent")}</h2><button class="btn bare" onclick={showAll}>{t("game.allClips")}</button></div>
      <ul class="clips">
        {#each clips as clip (clip.id)}
          <li><button aria-label={clip.title} onclick={() => openClip(clip.id)}><img src={address(`clip-thumb/${clip.id}`)} alt="" loading="lazy" />{#if clip.kind !== "screenshot"}<span class="num">{clock(clip.duration)}</span>{/if}</button></li>
        {/each}
      </ul>
    </section>
  {/if}

  {#if game.ignored}
    <p class="ignored"><Icon name="off" />{t("game.recordText")}</p>
  {:else}
    <Card title={t("game.settings")}>
      {@render line("quality", t("set.quality"), `${pictureName(record.height, record.fps)} · ${t("quality.clipSize", { length: span(30), size: bytes(sizeOf(record, 30)) })}`, quality, record.quality === "custom" ? numbers : undefined)}
      {@render line("replaySeconds", t("set.replaySeconds"), t("set.replaySeconds.about"), length)}
      {@render line("audio", t("section.sound"), t("section.sound.about"), nothing, tracks)}
      {@render line("cursor", t("set.cursor"), t("set.cursor.about"), pointer)}
    </Card>

    <Card title={t("game.events")}>
      <div class="line"><p class="dim events">{game.offers.length ? t("game.eventsText") : t("game.noEvents")}</p></div>
      {#each game.offers as event (event)}
        {const name = $derived(maybe(`event.${event}`, event))}
        <label class="line one"><span class="grow">{name}</span><Toggle on={game.events.includes(event)} label={name} onchange={(on) => flipEvent(event, on)} /></label>
      {/each}
    </Card>
  {/if}

  <Card title={t("game.files")}>
    <div class="line">
      <p class="dim words">{t("game.filesText")}</p>
      <div class="more files">
        {#each game.programs as program (program)}
          <span class="file">{program}{#if game.programs.length > 1}<button aria-label="{t('action.remove')}: {program}" onclick={() => saveGame(game, { programs: game.programs.filter((one) => one !== program) })}><Icon name="close" size={12} /></button>{/if}</span>
        {/each}
        <button class="btn bare" onclick={addFile}><Icon name="plus" size={16} />{t("game.addFile")}</button>
      </div>
    </div>
  </Card>

  <div class="end">
    <button class="btn bare" onclick={() => nav.go({ page: "settings", section: "recording" })}><Icon name="settings" />{t("game.generalSettings")}</button>
    {#if game.custom}<button class="btn bare danger" onclick={forget}><Icon name="trash" />{t("game.forget")}</button>{/if}
  </div>
</div>

<style>
  .page {
    display: grid;
    align-content: start;
    gap: 28px;
    height: 100%;
    padding: 26px max(28px, calc((100% - 820px) / 2)) 40px;
    overflow-y: auto;
    background: linear-gradient(to bottom, color-mix(in srgb, var(--tint, var(--stage)) 24%, var(--stage)), var(--stage) 300px) local;
  }
  header {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
  }
  .back {
    display: none;
  }
  .running {
    color: var(--good);
    font-weight: 600;
  }
  .record {
    display: flex;
    align-items: center;
    gap: 12px;
    font-weight: 550;
  }
  .head {
    display: flex;
    align-items: center;
    margin-bottom: 8px;
  }
  .head .btn {
    margin-inline-end: -13px;
  }
  .head h2 {
    font-size: 15px;
  }
  .clips {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 10px;
  }
  .clips button {
    position: relative;
    display: block;
    width: 100%;
    border-radius: var(--r1);
    overflow: hidden;
    transition: transform var(--quick) var(--ease);
  }
  .clips button:hover {
    transform: translateY(-2px);
  }
  .clips img {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    background: var(--raised);
  }
  .clips span {
    position: absolute;
    inset-inline-end: 5px;
    bottom: 5px;
    padding: 0 5px;
    border-radius: 4px;
    background: rgb(8 9 10 / 0.78);
    color: #fff;
    font-size: 11.5px;
    font-weight: 620;
  }
  .line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px 24px;
    padding: 15px 20px;
  }
  .line + .line {
    border-top: 1px solid var(--line);
  }
  .one {
    padding-block: 11px;
    font-weight: 550;
  }
  .words {
    flex: 1 1 220px;
    min-width: 0;
  }
  .events {
    text-wrap: pretty;
  }
  .own {
    display: flex;
    gap: 8px;
  }
  .role {
    display: flex;
    margin-inline-end: -3px;
  }
  .own span {
    color: var(--accent-text);
    font-weight: 550;
  }
  .own button {
    color: var(--dim);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .own button:hover {
    color: var(--text);
  }
  .control:empty {
    display: none;
  }
  .more {
    flex-basis: 100%;
  }
  .narrow {
    width: 130px;
  }
  .medium {
    width: 180px;
  }
  .tracks {
    display: grid;
    gap: 9px;
  }
  .tracks li {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .volume {
    width: min(220px, 36%);
  }
  .value {
    width: 42px;
    text-align: end;
  }
  .files {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .file {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 28px;
    padding: 0 10px;
    border-radius: var(--r1);
    background: var(--raised);
    font-size: 13px;
  }
  .file button {
    color: var(--dim);
  }
  .ignored {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 16px 20px;
    border-radius: var(--r2);
    background: var(--card);
    color: var(--dim);
  }
  .end {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-inline-start: -13px;
  }
  @media (max-width: 1100px) {
    .clips {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
  @media (max-width: 860px) {
    .back {
      display: inline-flex;
      margin-inline-end: -10px;
    }
  }
</style>
