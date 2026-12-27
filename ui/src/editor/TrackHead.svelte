<script lang="ts">
  import Icon, { type IconName } from "../components/Icon.svelte";
  import type { PictureTrack, SoundTrack } from "../lib/api";
  import { number, t } from "../lib/i18n.svelte";
  import { openContextMenu, openMenu, type MenuItem } from "../lib/menu.svelte";
  import { tip } from "../lib/tip.svelte";
  import { editor } from "./editor.svelte";
  import type { Lane } from "./lanes";
  import { COLOURS, colourOf, iconFor, roleOf } from "./palette";

  let { lane }: { lane: Lane } = $props();

  let naming = $state(false);
  let dragged = $state(false);
  const { track, side, index } = $derived(lane);
  const picture = $derived(side === "pictures" ? (track as PictureTrack) : null);
  const sound = $derived(side === "sounds" ? (track as SoundTrack) : null);
  const name = $derived((sound && roleOf(sound.name) ? t(`track.${roleOf(sound.name)!}`) : track.name) || (picture ? (index ? t("editor.layer", { n: index + 1 }) : t("editor.mainTrack")) : t("editor.soundTrack", { n: index + 1 })));
  const count = $derived((picture ? editor.project?.pictures.length : editor.project?.sounds.length) ?? 0);
  const effects = $derived(sound?.effects.some((effect) => effect.enabled) ?? false);

  const settings = () => {
    editor.select([]);
    editor.track = track.id;
    editor.tab = "mix";
  };

  const items = (): MenuItem[] => {
    // Pictures are counted from the bottom, so up means a higher number.
    const up = picture ? index + 1 : index - 1;
    const down = picture ? index - 1 : index + 1;
    return [
      ...(sound ? [{ label: t("editor.trackSettings"), icon: "settings" as const, run: settings }] : []),
      { label: t("editor.rename"), icon: "pencil", run: () => (naming = true) },
      { label: t("editor.duplicateTrack"), icon: "duplicate", run: () => editor.duplicateTrack(track.id) },
      ...(sound
        ? [{ label: t("editor.colour"), icon: "palette" as const, items: COLOURS.map((colour, at) => ({ label: t(`editor.tint.${at}` as "editor.tint.0"), checked: sound.color === at, image: swatch(colour), run: () => editor.patchTrack(track.id, { color: at }) })) }]
        : []),
      { label: t("editor.moveUp"), icon: "up", divided: true, disabled: up < 0 || up >= count, run: () => editor.moveTrack(track.id, up) },
      { label: t("editor.moveDown"), icon: "down", disabled: down < 0 || down >= count, run: () => editor.moveTrack(track.id, down) },
      { label: t("editor.removeTrack"), icon: "trash", danger: true, divided: true, run: () => editor.removeTrack(track.id) },
    ];
  };
  const swatch = (colour: string) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" rx="4" fill="${getComputedStyle(document.documentElement).getPropertyValue(colour).trim()}"/></svg>`)}`;

  function rename(event: Event) {
    const value = (event.currentTarget as HTMLInputElement).value.trim();
    if (naming && value !== track.name) editor.patchTrack(track.id, { name: value });
    naming = false;
  }

  /** Taken by the name, a track changes places with the ones it passes. */
  function carry(event: PointerEvent) {
    if (event.button !== 0 || naming) return;
    const node = event.currentTarget as HTMLElement;
    const start = event.clientY;
    const from = index;
    const step = lane.height + 3;
    const move = (event: PointerEvent) => {
      const passed = Math.round((event.clientY - start) / step) * (picture ? -1 : 1);
      if (!dragged && Math.abs(event.clientY - start) < 6) return;
      dragged = true;
      const to = Math.min(count - 1, Math.max(0, from + passed));
      if (to !== index) editor.moveTrack(track.id, to, false);
    };
    node.setPointerCapture(event.pointerId);
    node.addEventListener("pointermove", move);
    node.addEventListener("lostpointercapture", () => {
      node.removeEventListener("pointermove", move);
      if (dragged) editor.settle();
      dragged = false;
    }, { once: true });
  }
</script>

{#snippet button(icon: IconName, label: string, on: boolean, run: () => void, bad = false)}
  <button class={["tool", { on, bad: on && bad }]} aria-pressed={on} aria-label="{label}: {name}" {@attach tip(label)} onclick={(event) => (event.currentTarget.blur(), run())}><Icon name={icon} size={15} /></button>
{/snippet}

<div class={["head", { dragged, tall: lane.height > 66 }]} style:height="{lane.height}px" style:transform="translateY({lane.y}px)" style:--color={sound ? colourOf(sound.color) : "var(--faint)"} role="group" aria-label={name} oncontextmenu={(event) => openContextMenu(event, items)}>
  {#if naming}
    <!-- svelte-ignore a11y_autofocus -->
    <input value={track.name} placeholder={name} aria-label={t("editor.rename")} autofocus onblur={rename} onkeydown={(event) => (event.key === "Enter" ? event.currentTarget.blur() : event.key === "Escape" && (naming = false))} />
  {:else}
    <button class="name" onpointerdown={carry} ondblclick={() => (naming = true)} onclick={() => !dragged && sound && settings()} dir="auto"><i><Icon name={sound ? iconFor(sound.name, sound.color) : index ? "layer" : "recording"} size={15} /></i><span class="cut">{name}</span></button>
  {/if}
  <div class="tools">
    {#if picture}
      {@render button(picture.hidden ? "eyeOff" : "eye", t(picture.hidden ? "editor.showTrack" : "editor.hideTrack"), picture.hidden, () => editor.patchTrack(track.id, { hidden: !picture.hidden }))}
      {@render button(picture.locked ? "lock" : "unlock", t(picture.locked ? "editor.unlockTrack" : "editor.lockTrack"), picture.locked, () => editor.patchTrack(track.id, { locked: !picture.locked }))}
    {:else if sound}
      {@render button(sound.muted ? "speakerOff" : "speaker", t(sound.muted ? "editor.unmuteTrack" : "editor.muteTrack"), sound.muted, () => editor.patchTrack(track.id, { muted: !sound.muted }))}
      {@render button("headphones", t("editor.solo"), sound.solo, () => editor.patchTrack(track.id, { solo: !sound.solo }))}
      <span class="num faint level">{number(sound.volume * 100)}%{#if effects} FX{/if}</span>
    {/if}
    <button class="tool more" aria-label={t("editor.trackMenu", { name })} onclick={(event) => openMenu(event, items)}><Icon name="more" size={15} /></button>
  </div>
</div>

<style>
  .head {
    position: absolute;
    inset: 0 6px auto 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    padding-inline: 12px 2px;
    overflow: hidden;
  }
  .dragged {
    z-index: 2;
    border-radius: var(--r1);
    background: var(--raised);
  }
  .name {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    height: 20px;
    font-size: 12.5px;
    font-weight: 580;
    color: var(--dim);
  }
  .name:hover {
    color: var(--text);
  }
  i {
    flex: none;
    display: grid;
    margin-inline-start: -2px;
    color: var(--color);
  }
  input {
    width: 100%;
    height: 20px;
    padding: 0 5px;
    border: 0;
    border-radius: 4px;
    outline: 1.5px solid var(--accent-line);
    background: var(--raised);
    font-size: 13px;
    user-select: text;
  }
  .tools {
    display: flex;
    align-items: center;
    height: 20px;
    margin-inline-start: -4px;
  }
  .tool {
    display: grid;
    place-items: center;
    width: 24px;
    height: 20px;
    border-radius: calc(var(--round) * 6px);
    color: var(--faint);
  }
  .tool:hover {
    color: var(--text);
    background: var(--raised);
  }
  .on {
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .level {
    margin-inline-start: 4px;
    font-size: 11px;
    white-space: nowrap;
  }
  .more {
    margin-inline-start: auto;
    opacity: 0;
  }
  .head:hover .more,
  .more:focus-visible {
    opacity: 1;
  }
</style>
