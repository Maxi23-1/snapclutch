<script lang="ts">
  // Points at a few things on a page the first time it is opened. The page marks them with `data-tour`.
  import { onMount, tick } from "svelte";
  import { t, type Key } from "../lib/i18n.svelte";
  import { app, see } from "../lib/state.svelte";
  import Ticks from "./Ticks.svelte";

  let {
    name,
    steps,
    delay = 500,
  }: {
    /** Remembered under this once it was seen. */
    name: string;
    /** `at` is a `data-tour`. Steps whose place is not on the page are left out. */
    steps: { at: string; text: Key; title?: Key }[];
    /** Until the page stands still. */
    delay?: number;
  } = $props();

  const EDGE = 12;
  const GAP = 14;
  const PAD = 6;

  let shown = $state.raw<typeof steps>([]);
  let index = $state(0);
  let hole = $state.raw({ x: 0, y: 0, w: 0, h: 0 });
  let spot = $state.raw({ x: 0, y: 0 });
  let bubble = $state<HTMLElement | null>(null);
  const step = $derived(shown[index]);
  const last = $derived(index === shown.length - 1);

  const target = (at: string) => {
    const node = document.querySelector<HTMLElement>(`[data-tour="${at}"]`);
    return node?.checkVisibility() ? node : null;
  };

  onMount(() => {
    if (app.settings.seen.includes(name)) return;
    const timer = setInterval(() => {
      // Not over a dialog, and not before there is something to show.
      if (document.querySelector("dialog[open]")) return;
      const there = steps.filter(({ at }) => target(at));
      if (!there.length) return;
      clearInterval(timer);
      shown = there;
    }, delay);
    return () => clearInterval(timer);
  });

  function put() {
    const node = step && target(step.at);
    if (!node || !bubble) return;
    const box = node.getBoundingClientRect();
    const x = Math.max(4, box.left - PAD);
    const y = Math.max(4, box.top - PAD);
    hole = { x, y, w: Math.min(innerWidth - 4, box.right + PAD) - x, h: Math.min(innerHeight - 4, box.bottom + PAD) - y };
    const [w, h] = [bubble.offsetWidth, bubble.offsetHeight];
    const across = Math.max(EDGE, Math.min(hole.x + hole.w / 2 - w / 2, innerWidth - w - EDGE));
    const down = Math.max(EDGE, Math.min(hole.y + hole.h / 2 - h / 2, innerHeight - h - EDGE));
    if (hole.y + hole.h + GAP + h + EDGE <= innerHeight) spot = { x: across, y: hole.y + hole.h + GAP };
    else if (hole.y - GAP - h >= EDGE) spot = { x: across, y: hole.y - GAP - h };
    else if (hole.x + hole.w + GAP + w + EDGE <= innerWidth) spot = { x: hole.x + hole.w + GAP, y: down };
    else if (hole.x - GAP - w >= EDGE) spot = { x: hole.x - GAP - w, y: down };
    else spot = { x: across, y: innerHeight - h - EDGE * 2 };
  }

  $effect(() => {
    if (step) tick().then(put);
  });

  function finish() {
    shown = [];
    see(name);
  }
  const next = () => (last ? finish() : index++);

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "ArrowRight" || event.key === "ArrowDown") next();
    else if (event.key === "ArrowLeft" || event.key === "ArrowUp") index = Math.max(0, index - 1);
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<svelte:window onresize={put} />

{#if step}
  <dialog aria-label={t("tour.label")} {@attach (node) => node.showModal()} oncancel={(event) => (event.preventDefault(), finish())} {onkeydown} onclick={(event) => event.target === event.currentTarget && finish()}>
    <div class="hole" style:left="{hole.x}px" style:top="{hole.y}px" style:width="{hole.w}px" style:height="{hole.h}px"></div>
    <div class={["bubble", { moves: index > 0 }]} bind:this={bubble} style:transform="translate({spot.x}px, {spot.y}px)">
      {#if step.title}<h2>{t(step.title)}</h2>{/if}
      <p aria-live="polite">{t(step.text)}</p>
      <div class="foot">
        {#if shown.length > 1}<span class="where" role="img" aria-label={t("tour.step", { step: index + 1, total: shown.length })}><Ticks value={(index + 1) / shown.length} height={8} /></span>{/if}
        <span class="grow"></span>
        {#if !last}<button class="btn bare" onclick={finish}>{t("action.skip")}</button>{/if}
        <!-- svelte-ignore a11y_autofocus -->
        <button class="btn main" autofocus onclick={next}>{t(last ? "action.done" : "action.next")}</button>
      </div>
    </div>
  </dialog>
{/if}

<style>
  dialog {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    max-width: none;
    max-height: none;
    padding: 0;
    border: 0;
    outline: none;
    background: none;
    color: var(--text);
    overflow: hidden;
    animation: appear var(--slow);
  }
  dialog::backdrop {
    background: none;
  }
  .hole {
    position: absolute;
    border-radius: var(--r2);
    box-shadow: 0 0 0 2px var(--accent), 0 0 0 200vmax var(--shade);
    pointer-events: none;
  }
  .bubble {
    position: absolute;
    /* The place is worked out from the left, whatever the language. */
    top: 0;
    left: 0;
    width: min(320px, calc(100vw - 24px));
    padding: 16px;
    border-radius: var(--r2);
    background: var(--card);
    box-shadow: var(--shadow), 0 0 0 1px var(--line);
  }
  .moves {
    transition: transform var(--slow) var(--ease);
  }
  h2 {
    margin-bottom: 4px;
  }
  p {
    font-size: 16px;
    text-wrap: pretty;
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 14px;
  }
  .where {
    width: 62px;
  }
</style>
