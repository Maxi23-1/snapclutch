<script lang="ts">
  // Screenshots, and single pictures out of clips.
  import { onMount } from "svelte";
  import Icon from "../../components/Icon.svelte";
  import Slider from "../../components/Slider.svelte";
  import Panel from "../../editor/panel/Panel.svelte";
  import type { LibraryClip } from "../../lib/api";
  import { address } from "../../lib/bridge";
  import { clock, fine } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { pictureOf } from "../../lib/pictures";
  import { app, toast } from "../../lib/state.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { keysOf, pick } from "../commands";
  import type { Point } from "../sheet";
  import { studio } from "../studio.svelte";
  import { byKey, carry } from "./carry";

  let query = $state("");
  let most = $state(40);
  const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const found = $derived(app.clips.filter((clip) => clip.trashed === null && clip.id !== studio.clip && plain(`${clip.title} ${app.gameById.get(clip.game ?? "")?.name ?? ""}`).includes(plain(query.trim()))));
  const shots = $derived(found.filter((clip) => clip.kind === "screenshot"));
  const clips = $derived(found.filter((clip) => clip.kind !== "screenshot"));

  /** The clip that a picture is looked for in. */
  let open = $state.raw<LibraryClip | null>(null);
  let at = $state(0);
  let video = $state<HTMLVideoElement | null>(null);
  let wanted: number | null = null;
  function look(clip: LibraryClip) {
    open = clip;
    at = clip.markers[0]?.at ?? clip.duration / 2;
  }
  $effect(() => {
    if (!video) return;
    if (video.seeking) wanted = at;
    else video.currentTime = at;
  });
  function take(place?: Point) {
    if (!video || !video.videoWidth || !open) return toast(t("image.notReady"));
    const canvas = new OffscreenCanvas(video.videoWidth, video.videoHeight);
    canvas.getContext("2d")!.drawImage(video, 0, 0);
    studio.place(studio.pictures.put(canvas), { name: `${open.title} ${clock(at)}` }, place);
  }
  onMount(() => () => {
    video?.removeAttribute("src");
    video?.load();
  });
</script>

{#if open}
  <div class="still">
    <button class="btn bare" onclick={() => (open = null)}><span class="mirror"><Icon name="back" size={16} /></span><span class="cut" dir="auto">{open.title}</span></button>
    <!-- svelte-ignore a11y_media_has_caption -->
    <video bind:this={video} src={address(`clip/${open.id}`)} poster={address(`clip-thumb/${open.id}`)} crossorigin="anonymous" muted playsinline preload="auto" onloadeddata={(event) => (event.currentTarget.currentTime = at)} onseeked={(event) => wanted !== null && ((event.currentTarget.currentTime = wanted), (wanted = null))} onpointerdown={(event) => carry(event, { picture: address(`clip-thumb/${open!.id}`), title: clock(at) }, (place) => place && take(place))}></video>
    <Slider value={at} max={Math.max(0.1, open.duration)} step={0.01} label={t("image.moment")} text={fine(at)} oninput={(value) => (at = value)} />
    <div class="row">
      <span class="num grow">{fine(at)}</span>
      <button class="btn icon bare" aria-label={t("player.frameBack")} {@attach tip(t("player.frameBack"))} onclick={() => (at = Math.max(0, at - 1 / (open!.fps || 30)))}><Icon name="frameBack" size={16} /></button>
      <button class="btn icon bare" aria-label={t("player.frameNext")} {@attach tip(t("player.frameNext"))} onclick={() => (at = Math.min(open!.duration, at + 1 / (open!.fps || 30)))}><Icon name="frameNext" size={16} /></button>
    </div>
    {#if open.markers.length}
      <div class="marks">{#each open.markers as marker (marker.at)}<button class="num" onclick={() => (at = marker.at)}>{clock(marker.at)}</button>{/each}</div>
    {/if}
    <button class="btn main" onclick={() => take()}><Icon name="screenshot" size={17} />{t("image.takeStill")}</button>
  </div>
{:else}
  <Panel bind:query placeholder={t("image.searchLibrary")}>
    {#snippet top()}<button class="btn icon" aria-label={t("image.addFile")} {@attach tip(t("image.addFile"), keysOf("add"))} onclick={() => void pick()}><Icon name="import" size={17} /></button>{/snippet}
    {#if shots.length}
      <h3>{t("image.screenshots")}</h3>
      <ul class="cards">
        {#each shots.slice(0, most) as clip (clip.id)}
          <li>
            <button class="card" aria-label={t("editor.addNamed", { name: clip.title })} onpointerdown={(event) => carry(event, { picture: pictureOf(clip), title: clip.title }, (at) => void studio.addClip(clip, at))} onkeydown={(event) => byKey(event, () => void studio.addClip(clip))}>
              <span class="shot"><img src={pictureOf(clip)} alt="" loading="lazy" /></span><span class="cut" dir="auto">{clip.title}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if clips.length}
      <h3>{t("image.fromClips")}</h3>
      <ul class="cards">
        {#each clips.slice(0, most) as clip (clip.id)}
          <li>
            <button class="card" aria-label={clip.title} onclick={() => look(clip)}>
              <span class="shot"><img src={pictureOf(clip)} alt="" loading="lazy" /><span class="time num">{clock(clip.duration)}</span></span><span class="cut" dir="auto">{clip.title}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if !found.length}<p class="dim minor">{query ? t("editor.noneFound", { query }) : t("editor.noClips")}</p>{/if}
    {#if Math.max(shots.length, clips.length) > most}<button class="btn bare more" onclick={() => (most += 80)}>{t("editor.showMore")}</button>{/if}
  </Panel>
{/if}

<style>
  .still {
    display: grid;
    gap: 8px;
    padding: 8px 12px;
  }
  .still > .btn.bare {
    justify-content: start;
    justify-self: start;
    max-width: 100%;
    padding-inline-start: 6px;
  }
  video {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    border-radius: var(--r1);
    background: #000;
    cursor: grab;
    touch-action: none;
  }
  .still .row {
    gap: 2px;
    margin-top: -4px;
  }
  .marks {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .marks button {
    padding: 3px 7px;
    border-radius: calc(var(--round) * 8px);
    background: color-mix(in srgb, var(--marker) 17%, transparent);
    color: var(--marker);
    font-size: 12.5px;
    font-weight: 600;
  }
  .more {
    width: 100%;
    margin-top: 10px;
  }
</style>
