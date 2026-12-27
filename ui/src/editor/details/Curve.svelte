<script lang="ts">
  // How a number goes over the length of a clip. Keys are dragged, and each has its own way to the next.
  import type { Animated, Ease } from "../../lib/api";
  import { t } from "../../lib/i18n.svelte";
  import * as edit from "../edit";
  import { editor } from "../editor.svelte";
  import { EASES, valueAt } from "../scene";
  import Icon from "../../components/Icon.svelte";
  import { tip } from "../../lib/tip.svelte";

  let { label, animated, start, length, low, high, onchange }: { label: string; animated: Animated; start: number; length: number; low: number; high: number; onchange: (next: Animated, done: boolean) => void } = $props();

  const EASE_NAMES = Object.keys(EASES) as Ease[];
  const HEIGHT = 76;
  const PAD = 9;
  const STEPS = 120;
  let width = $state(240);
  let picked = $state(0);

  // The curve fills the height, whatever its values are. While a key is dragged the frame holds still.
  let held = $state.raw<[number, number] | null>(null);
  const frame = $derived.by((): [number, number] => {
    if (held) return held;
    const values = animated.keys.map((key) => key.value);
    const [least, most] = [Math.min(...values), Math.max(...values)];
    const room = Math.max((most - least) * 0.3, (high - low) * 0.04);
    return [least - room, most + room];
  });
  const xOf = (at: number) => PAD + (at / length) * (width - PAD * 2);
  const yOf = (value: number) => PAD + (1 - (value - frame[0]) / (frame[1] - frame[0])) * (HEIGHT - PAD * 2);
  const path = $derived(Array.from({ length: STEPS + 1 }, (_, step) => `${step ? "L" : "M"}${xOf((step / STEPS) * length).toFixed(1)} ${yOf(valueAt(animated, (step / STEPS) * length)).toFixed(1)}`).join(""));
  const now = $derived(editor.now - start);
  const chosen = $derived(animated.keys[Math.min(picked, animated.keys.length - 1)]);
  /** The way from the last key leads nowhere. */
  const leads = $derived(picked < animated.keys.length - 1);

  function drag(event: PointerEvent, index: number) {
    if (event.button !== 0) return;
    event.stopPropagation();
    picked = index;
    const node = event.currentTarget as Element;
    const box = node.closest("svg")!.getBoundingClientRect();
    const before = animated;
    held = frame;
    let moved = false;
    const [x, y] = [event.clientX, event.clientY];
    const move = (event: PointerEvent) => {
      if (!moved && Math.hypot(event.clientX - x, event.clientY - y) < 3) return;
      moved = true;
      const [least, most] = [before.keys[index - 1]?.at ?? -0.01, before.keys[index + 1]?.at ?? length + 0.01];
      const at = Math.min(most - 0.01, Math.max(least + 0.01, ((event.clientX - box.left - PAD) / (width - PAD * 2)) * length));
      const value = held![0] + (1 - (event.clientY - box.top - PAD) / (HEIGHT - PAD * 2)) * (held![1] - held![0]);
      onchange(edit.patchKey(before, index, { at: Math.min(length, Math.max(0, at)), value: Math.min(high, Math.max(low, event.shiftKey ? before.keys[index].value : value)) }), false);
    };
    const up = () => {
      node.removeEventListener("pointermove", move as EventListener);
      held = null;
      if (moved) editor.settle();
      else editor.go(start + before.keys[index].at, true);
    };
    node.setPointerCapture(event.pointerId);
    node.addEventListener("pointermove", move as EventListener);
    node.addEventListener("lostpointercapture", up, { once: true });
  }
  const shape = (ease: Ease) => Array.from({ length: 17 }, (_, step) => `${step ? "L" : "M"}${(3 + step * 0.875).toFixed(2)} ${(15 - EASES[ease](step / 16) * 10).toFixed(2)}`).join("");
</script>

<div class="curve" bind:clientWidth={width} dir="ltr">
  <svg {width} height={HEIGHT} role="group" aria-label={label}>
    {#if now >= 0 && now <= length}<line x1={xOf(now)} x2={xOf(now)} y1="0" y2={HEIGHT} />{/if}
    <path d={path} />
    {#each animated.keys as key, index (index)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <g transform="translate({xOf(key.at)} {yOf(key.value)})" class={{ picked: key === chosen }} onpointerdown={(event) => drag(event, index)}><circle r="11" /><rect x="-4" y="-4" width="8" height="8" transform="rotate(45)" /></g>
    {/each}
  </svg>
  <div class="eases" role="radiogroup" aria-label={t("editor.ease")}>
    {#each EASE_NAMES as ease (ease)}
      <button role="radio" aria-checked={leads && chosen.ease === ease} aria-label={t(`editor.ease.${ease}`)} disabled={!leads} {@attach tip(t(`editor.ease.${ease}`))} onclick={() => onchange(edit.patchKey(animated, picked, { ease }), true)}><svg width="20" height="20" viewBox="0 0 20 20"><path d={shape(ease)} /></svg></button>
    {/each}
    <button class="gone" aria-label={t("editor.removeKeys")} {@attach tip(t("editor.removeKeys"))} onclick={() => onchange({ value: valueAt(animated, Math.max(0, now)), keys: [] }, true)}><Icon name="trash" size={15} /></button>
  </div>
</div>

<style>
  .curve {
    margin: 2px 0 10px;
    border-radius: var(--r1);
    background: var(--card);
    overflow: hidden;
  }
  svg {
    display: block;
    overflow: visible;
  }
  path {
    fill: none;
    stroke: var(--text);
    stroke-width: 1.6;
    stroke-linejoin: round;
  }
  line {
    stroke: var(--accent-line);
  }
  circle {
    fill: transparent;
  }
  g {
    cursor: grab;
  }
  rect {
    fill: var(--dim);
  }
  .picked rect {
    fill: var(--text);
    stroke: var(--card);
    stroke-width: 2;
    paint-order: stroke;
  }
  .eases {
    display: flex;
    padding: 0 4px 4px;
  }
  .eases button {
    flex: 1;
    display: grid;
    place-items: center;
    height: 26px;
    border-radius: 5px;
    color: var(--dim);
  }
  .eases path {
    stroke: currentcolor;
  }
  .eases button:hover {
    background: var(--raised);
    color: var(--text);
  }
  .eases button[aria-checked="true"] {
    background: var(--hover);
    color: var(--text);
  }
  .eases button:disabled {
    opacity: 0.35;
    pointer-events: none;
  }
</style>
