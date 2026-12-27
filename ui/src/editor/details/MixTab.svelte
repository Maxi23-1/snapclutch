<script lang="ts">
  // How loud each track is next to the others, and what is done to all of it.
  import Icon from "../../components/Icon.svelte";
  import Slider from "../../components/Slider.svelte";
  import { percent } from "../../lib/format";
  import { number, t } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { editor } from "../editor.svelte";
  import { colourName, colourOf, iconFor, roleOf } from "../palette";
  import Amount from "./Amount.svelte";
  import Chain from "./Chain.svelte";
  import Part from "./Part.svelte";

  const project = $derived(editor.project!);
</script>

{#if project.sounds.length}
  <ul>
    {#each project.sounds as track, index (track.id)}
      {const role = $derived(roleOf(track.name))}
      {const name = $derived((role ? t(`track.${role}`) : track.name) || t("editor.soundTrack", { n: index + 1 }))}
      {const open = $derived(editor.track === track.id)}
      <li class={{ open }}>
        <div class="head">
          <button class="name" aria-expanded={open} onclick={() => (editor.track = open ? null : track.id)}><i style:color={colourOf(track.color)}><Icon name={iconFor(track.name, track.color)} size={16} /></i><span class="cut" dir="auto">{name}</span></button>
          <button class="small" aria-label={t("editor.solo")} aria-pressed={track.solo} {@attach tip(t("editor.solo"))} onclick={() => editor.patchTrack(track.id, { solo: !track.solo })}><Icon name="headphones" size={16} /></button>
          <button class="small" aria-label={track.muted ? t("player.unmute") : t("player.mute")} aria-pressed={track.muted} {@attach tip(track.muted ? t("player.unmute") : t("player.mute"))} onclick={() => editor.patchTrack(track.id, { muted: !track.muted })}><Icon name={track.muted ? "speakerOff" : "speaker"} size={16} /></button>
        </div>
        {#if open}
          <Amount label={t("editor.volume")} value={track.volume} min={0} max={4} times={100} unit="%" reset={1} colour={colourName(track.color)} oninput={(volume, done) => editor.patchTrack(track.id, { volume }, done)} />
          <Amount label={t("editor.pan")} value={track.pan} min={-1} max={1} step={0.02} times={100} unit="%" reset={0} oninput={(pan, done) => editor.patchTrack(track.id, { pan }, done)} />
          <div class="chain"><Chain effects={track.effects} onchange={(effects, done) => editor.patchTrack(track.id, { effects }, done)} /></div>
        {:else}
          <div class={["level", { muted: track.muted }]}><Slider value={Math.min(2, track.volume)} max={2} colour={colourName(track.color)} label="{name}: {t('editor.volume')}" text={percent(track.volume)} reset={1} oninput={(volume) => editor.patchTrack(track.id, { volume }, false)} onchange={(volume) => editor.patchTrack(track.id, { volume })} /><span class="num faint">{number(track.volume * 100)}%</span></div>
        {/if}
      </li>
    {/each}
  </ul>
{:else}
  <p class="dim none">{t("editor.noTracks")}</p>
{/if}
<Part id="master" title={t("editor.everything")}>
  <Amount label={t("editor.volume")} value={project.volume} min={0} max={4} times={100} unit="%" reset={1} oninput={(volume, done) => editor.patch({ volume }, done)} />
  <Chain effects={project.effects} onchange={(effects, done) => editor.patch({ effects }, done)} />
</Part>

<style>
  ul {
    display: grid;
    gap: 5px;
    padding: 12px 0 8px;
  }
  li {
    padding: 2px 10px 6px;
    border-radius: var(--r1);
    background: var(--card);
  }
  .head {
    display: flex;
    align-items: center;
    height: 32px;
  }
  .name {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: 100%;
    font-size: 14px;
    font-weight: 600;
  }
  .name i {
    flex: none;
    display: grid;
  }
  .small {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 6px;
    color: var(--faint);
  }
  .small:hover {
    background: var(--raised);
    color: var(--text);
  }
  .small[aria-pressed="true"] {
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .level {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
  }
  .level .num {
    width: 38px;
    text-align: end;
  }
  .muted {
    opacity: 0.5;
  }
  .chain {
    padding-top: 6px;
  }
  .none {
    padding: 14px 0;
  }
</style>
