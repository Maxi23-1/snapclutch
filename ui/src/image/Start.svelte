<script lang="ts">
  // No picture is open: where one can come from.
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import Num from "../components/Num.svelte";
  import Segments from "../components/Segments.svelte";
  import { snip, snipVideo, takeScreenshot } from "../lib/actions";
  import { pickFiles } from "../lib/bridge";
  import { timeOfDay, day } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { nav } from "../lib/nav.svelte";
  import { pictureOf } from "../lib/pictures";
  import { app } from "../lib/state.svelte";
  import { readDraft, type Draft } from "./drafts";
  import { LARGEST } from "./sheet";
  import { studio } from "./studio.svelte";

  const SIZES: [string, number, number][] = [["image.new.screen", 1920, 1080], ["image.new.square", 1080, 1080], ["image.new.story", 1080, 1920], ["image.new.thumbnail", 1280, 720], ["image.new.emote", 512, 512]];
  let width = $state(1920);
  let height = $state(1080);
  let ground = $state<"white" | "dark" | "none">("white");
  let draft = $state.raw<Draft | null>(null);
  onMount(() => void readDraft().then((found) => (draft = found ?? null)));

  const shots = $derived(app.clips.filter((clip) => clip.trashed === null && clip.kind === "screenshot").slice(0, 12));
  const create = () => studio.openEmpty(width, height, { white: "#ffffff", dark: "#17181a", none: null }[ground]);
  async function open() {
    const [path] = await pickFiles({ filters: [{ name: t("image.pictures"), extensions: ["png", "jpg", "jpeg", "webp", "bmp", "gif"] }] });
    if (path) await studio.addFrom({ type: "file", path }, { name: path.split(/[\\/]/).at(-1)!.replace(/\.\w+$/, "") });
  }
</script>

<section>
  <div class="page">
    <h1>{t("page.image")}</h1>
    <div class="ways">
      <button onclick={() => void snip()}><span class="tile" style:--tint="var(--shot)"><Icon name="snip" size={22} /></span><strong>{t("image.start.snip")}</strong><small class="dim">{t("image.start.snipText")}</small></button>
      <button onclick={() => void takeScreenshot()}><span class="tile" style:--tint="var(--shot)"><Icon name="screenshot" size={22} /></span><strong>{t("shell.screenshot")}</strong><small class="dim">{t("image.start.shotText")}</small></button>
      <button disabled={app.recording.stats?.recording != null} onclick={() => void snipVideo()}><span class="tile" style:--tint="var(--recording)"><Icon name="snipVideo" size={22} /></span><strong>{t("hotkey.snipVideo")}</strong><small class="dim">{t("image.start.videoText")}</small></button>
      <button onclick={() => void studio.openClipboard()}><span class="tile"><Icon name="paste" size={22} /></span><strong>{t("image.start.clipboard")}</strong><small class="dim">{t("image.start.clipboardText")}</small></button>
      <button onclick={open}><span class="tile" style:--tint="var(--import)"><Icon name="folder" size={22} /></span><strong>{t("image.start.file")}</strong><small class="dim">{t("image.start.fileText")}</small></button>
    </div>

    {#if draft}
      <div class="draft"><span class="tile"><Icon name="clock" size={20} /></span><div class="grow"><strong class="cut">{draft.title || t("image.untitled")}</strong><small class="dim">{t("image.draftText", { when: `${day(draft.at)}, ${timeOfDay(draft.at)}` })}</small></div><button class="btn main" onclick={() => void studio.openDraft()}>{t("image.goOn")}</button></div>
    {/if}

    <h2>{t("image.new")}</h2>
    <form onsubmit={(event) => (event.preventDefault(), create())}>
      <div class="sizes">
        {#each SIZES as [name, w, h] (name)}
          <button type="button" aria-pressed={width === w && height === h} onclick={() => ((width = w), (height = h))}><i style:aspect-ratio="{w} / {h}" class={{ tall: h > w }}></i><strong>{t(name as "image.new.screen")}</strong><small class="dim num">{w} × {h}</small></button>
        {/each}
      </div>
      <div class="row">
        <Num value={width} min={1} max={LARGEST} unit="px" label={t("image.wide")} width={116} onchange={(value) => (width = value)} /><span class="dim">×</span><Num value={height} min={1} max={LARGEST} unit="px" label={t("image.high")} width={116} onchange={(value) => (height = value)} />
        <Segments value={ground} label={t("editor.background")} options={(["white", "dark", "none"] as const).map((value) => ({ value, label: t(`image.ground.${value}`) }))} onchange={(value) => (ground = value)} />
        <button class="btn main"><Icon name="plus" size={17} />{t("image.create")}</button>
      </div>
    </form>

    {#if shots.length}
      <h2>{t("image.recent")}</h2>
      <ul>
        {#each shots as clip (clip.id)}
          <li><button class="card" onclick={() => nav.go({ page: "image", clip: clip.id })}><img src={pictureOf(clip)} alt="" loading="lazy" /><strong class="cut" dir="auto">{clip.title}</strong><small class="dim">{day(clip.created)}, {timeOfDay(clip.created)}</small></button></li>
        {/each}
      </ul>
    {/if}
  </div>
</section>

<style>
  section {
    flex: 1;
    min-width: 0;
    background: var(--stage);
    border-start-start-radius: var(--r3);
    overflow-y: auto;
  }
  .page {
    max-width: 1120px;
    margin: 0 auto;
    padding: 30px 32px 48px;
    animation: appear var(--quick);
  }
  h2 {
    margin: 30px 0 12px;
  }
  strong,
  small {
    display: block;
  }
  small {
    font-size: 12.5px;
  }
  .ways {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 12px;
    margin-top: 20px;
  }
  .ways button {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding: 16px;
    border-radius: var(--r2);
    background: var(--card);
    transition: background var(--quick);
  }
  .ways button:disabled {
    opacity: 0.5;
    pointer-events: none;
  }
  .ways button:hover {
    background: var(--raised);
  }
  .ways .tile {
    width: 42px;
    height: 42px;
    margin-bottom: 14px;
  }
  .draft {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-top: 12px;
    padding: 12px 16px;
    border-radius: var(--r2);
    background: var(--card);
  }
  form {
    display: grid;
    gap: 14px;
  }
  .sizes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(132px, 1fr));
    gap: 10px;
  }
  .sizes button {
    display: grid;
    grid-template-rows: 58px auto auto;
    justify-items: center;
    padding: 14px 10px 11px;
    border-radius: var(--r2);
    background: var(--card);
    text-align: center;
    transition: background var(--quick);
  }
  .sizes button:hover {
    background: var(--raised);
  }
  .sizes [aria-pressed="true"] {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1.5px var(--accent-line);
  }
  i {
    align-self: center;
    width: 52px;
    max-height: 46px;
    border-radius: 3px;
    border: 1.6px solid var(--faint);
  }
  .tall,
  i[style*="1080 / 1080"],
  i[style*="512 / 512"] {
    width: auto;
    height: 42px;
  }
  .row {
    flex-wrap: wrap;
  }
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 16px;
  }
  .card {
    display: block;
    width: 100%;
    padding-bottom: 10px;
    border-radius: var(--r2);
    background: var(--card);
    overflow: hidden;
    transition: background var(--quick);
  }
  .card:hover {
    background: var(--raised);
  }
  .card > :is(strong, small) {
    padding-inline: 12px;
  }
  img {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    margin-bottom: 8px;
    object-fit: cover;
  }
</style>
