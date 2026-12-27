<script lang="ts">
  // The sounds of what is selected: how loud, how fast, repairs, and effects.
  import Icon, { type IconName } from "../../components/Icon.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import type { SoundClip } from "../../lib/api";
  import { number, t } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { pulse } from "../beats.svelte";
  import { keysOf } from "../commands";
  import * as edit from "../edit";
  import { editor, type SoundTool } from "../editor.svelte";
  import { colourName, colourOf, roleOf } from "../palette";
  import Amount from "./Amount.svelte";
  import Chain from "./Chain.svelte";
  import Line from "./Line.svelte";
  import Part from "./Part.svelte";
  import Speed from "./Speed.svelte";

  let strength = $state(0.8);
  const clip = $derived(editor.tuned[0] as SoundClip | undefined);
  const trackOf = (clip: SoundClip) => editor.project!.sounds.find((track) => track.clips.includes(clip));
  const nameOf = (clip: SoundClip) => {
    const name = trackOf(clip)?.name ?? "";
    const role = roleOf(name);
    return (role ? t(`track.${role}`) : name) || clip.name || t("editor.sound");
  };
  /** The sounds of one recording, which can be changed alone or together. */
  const several = $derived(editor.sounds.length > 1 ? editor.sounds.slice(0, 8) : []);
  const set = (change: Partial<SoundClip>, done: boolean) => editor.changeSounds((one) => ({ ...one, ...change }), done);
  const longest = $derived(clip ? Math.max(0.05, Math.min(10, clip.length)) : 1);
  const beats = $derived(clip ? pulse.of(clip.media) : null);
  const tool = (type: SoundTool, amount: number, label: "editor.isolating" | "editor.removingNoise" | "editor.splitting") => editor.run(type, amount, label);
</script>

{#snippet repair(icon: IconName, name: string, about: string, run: () => void)}
  <button class="repair" disabled={!!editor.busy} {@attach tip(about)} onclick={run}><Icon name={icon} size={17} /><span class="cut">{name}</span></button>
{/snippet}

{#if several.length}
  <div class="which" role="group" aria-label={t("editor.whichSound")}>
    <button aria-pressed={!editor.sound} onclick={() => (editor.sound = null)}>{t("editor.allSounds")}</button>
    {#each several as one (one.id)}
      <button aria-pressed={editor.sound === one.id} onclick={() => (editor.sound = one.id)}><i style:background={colourOf(trackOf(one)?.color ?? 0)}></i><span class="cut">{nameOf(one)}</span></button>
    {/each}
  </div>
{/if}
{#if clip}
  <Part id="level" title={t("editor.volume")}>
    <Amount label={t("editor.volume")} value={clip.gain} min={0} max={4} step={0.01} times={100} unit="%" reset={1} colour={colourName(trackOf(clip)?.color ?? 0)} oninput={(gain, done) => set({ gain }, done)} />
    <div class="two">
      <Amount label={t("editor.fadeIn")} value={Math.min(clip.fadeIn, longest)} min={0} max={longest} step={0.01} unit="s" reset={0} oninput={(value, done) => editor.changeSounds((one) => ({ ...one, fadeIn: edit.whole(Math.min(value, one.length - one.fadeOut)) }), done)} />
      <Amount label={t("editor.fadeOut")} value={Math.min(clip.fadeOut, longest)} min={0} max={longest} step={0.01} unit="s" reset={0} oninput={(value, done) => editor.changeSounds((one) => ({ ...one, fadeOut: edit.whole(Math.min(value, one.length - one.fadeIn)) }), done)} />
    </div>
    <Line label={t("editor.volumeLines")}><div class="row"><Toggle on={editor.lines} label={t("editor.volumeLines")} onchange={(on) => (editor.lines = on)} /></div></Line>
    {#if editor.lines}
      <p class="faint minor">{t("editor.linesHint")}</p>
      {#if clip.points.length}<button class="btn bare" onclick={() => set({ points: [] }, true)}>{t("editor.flatLine")}</button>{/if}
    {/if}
    <button class="btn" disabled={!!editor.busy} {@attach tip(t("editor.evenOutAbout"))} onclick={() => editor.evenOut()}><Icon name="speaker" size={17} />{t("editor.evenOut")}</button>
  </Part>
  <Part id="pitch" title={t("editor.pitch")}>
    <Amount label={t("editor.pitch")} value={clip.pitch} min={-24} max={24} step={0.5} unit="st" reset={0} oninput={(pitch, done) => set({ pitch }, done)} />
    {#if clip.speed !== 1}
      {const tape = $derived(Math.round(12 * Math.log2(clip.speed) * 100) / 100)}
      <Line label={t("editor.likeTape")}><Toggle on={Math.abs(clip.pitch - tape) < 0.02} label={t("editor.likeTape")} onchange={(on) => set({ pitch: on ? Math.max(-24, Math.min(24, tape)) : 0 }, true)} /></Line>
    {/if}
  </Part>
  {#if !editor.picture}<Speed {clip} />{/if}
  <Part id="repair" title={t("editor.repairs")}>
    <div class="repairs">
      {@render repair("voice", t("editor.voiceOnly"), t("editor.voiceOnlyAbout"), () => tool("voice", strength, "editor.isolating"))}
      {@render repair("wand", t("editor.noise"), t("editor.noiseAbout"), () => tool("noise", strength, "editor.removingNoise"))}
      {@render repair("music", t("editor.karaoke"), t("editor.karaokeAbout"), () => tool("karaoke", 1, "editor.splitting"))}
      {@render repair("mic", t("editor.singer"), t("editor.singerAbout"), () => tool("singer", 1, "editor.splitting"))}
      {@render repair("scissors", t("editor.cutSilences"), t("editor.cutSilencesAbout"), () => editor.cutSilences())}
    </div>
    <Amount label={t("editor.strength")} value={strength} min={0} max={1} step={0.05} times={100} unit="%" reset={0.8} oninput={(value) => (strength = value)} />
  </Part>
  <Part id="chain" title={t("editor.panel.effects")}><Chain effects={clip.effects} onchange={(effects, done) => set({ effects }, done)} /></Part>
  <Part id="beats" title={t("editor.beats")} closed>
    {#if beats}<p class="num bpm"><strong>{number(beats.bpm * clip.speed, 1)}</strong> {t("editor.bpm")}</p>{/if}
    <div class="repairs">
      {@render repair("line", editor.beaten.has(clip.media) ? t("editor.hideBeats") : t("editor.findBeats"), t("editor.findBeatsAbout"), () => editor.showBeats())}
      {@render repair("metronome", t("editor.takeTempo"), t("editor.takeTempoAbout"), () => editor.takeTempo())}
      {@render repair("speed", t("editor.matchTempo"), t("editor.matchTempoAbout"), () => editor.matchTempo())}
    </div>
  </Part>
{:else if editor.picture}
  <div class="none">
    <p class="dim">{t("editor.noSound")}</p>
    {#if editor.media.get(edit.sourceOf(editor.picture) ?? "")?.sounds.length}<button class="btn" onclick={() => editor.restoreSound()}>{t("editor.restoreSound")}</button>{/if}
  </div>
{/if}
{#if editor.isLinked}<button class="btn bare unlink" {@attach tip(t("editor.unlinkAbout"), keysOf("link"))} onclick={() => editor.unlink()}><Icon name="unlink" size={17} />{t("editor.detach")}</button>{/if}

<style>
  .which {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    padding: 12px 0 6px;
  }
  .which button {
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 130px;
    height: 28px;
    padding: 0 10px;
    border-radius: var(--r1);
    background: var(--card);
    color: var(--dim);
    font-size: 13px;
    font-weight: 600;
  }
  .which button:hover {
    color: var(--text);
  }
  .which button[aria-pressed="true"] {
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .which i {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    column-gap: 18px;
  }
  .btn {
    margin: 4px 0;
  }
  .repairs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 5px;
    margin-bottom: 4px;
  }
  .repair {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: 36px;
    padding: 0 10px;
    border-radius: var(--r1);
    background: var(--card);
    font-size: 13.5px;
    font-weight: 560;
  }
  .repair:hover {
    background: var(--raised);
  }
  .repair:disabled {
    opacity: 0.5;
  }
  .bpm {
    margin-bottom: 8px;
    color: var(--dim);
  }
  .bpm strong {
    color: var(--text);
    font-size: 20px;
  }
  .none {
    display: grid;
    gap: 10px;
    justify-items: start;
    padding: 16px 0;
  }
  .unlink {
    margin: 8px 0 14px -10px;
  }
</style>
