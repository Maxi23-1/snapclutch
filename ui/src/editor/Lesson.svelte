<script lang="ts">
  // The first minutes in the editor. It points at one thing after the other and goes on once somebody has
  // done it. Everything else can be used meanwhile.
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import Keys from "../components/Keys.svelte";
  import Ticks from "../components/Ticks.svelte";
  import { t, type Key } from "../lib/i18n.svelte";
  import { app, see } from "../lib/state.svelte";
  import { keysOf, type CommandId } from "./commands";
  import { clipsOf } from "./edit";
  import { editor } from "./editor.svelte";
  import { ui } from "./ui.svelte";

  interface Step {
    at: string;
    text: Key;
    keys?: CommandId;
    /** Whether it was done, compared with how things were when the step began. */
    done?: () => boolean;
  }
  const NAME = "editor";
  const PAD = 5;
  const count = () => (editor.project ? clipsOf(editor.project).length : 0);

  let active = $state(!app.settings.seen.includes(NAME));
  let index = $state(0);
  let praise = $state(false);
  let before = { count: 0, now: 0 };
  let hole = $state.raw<DOMRect | null>(null);
  let size = $state({ width: 300, height: 120 });

  const STEPS: Step[] = [
    { at: "side", text: "editor.lesson.add", done: () => count() > before.count },
    { at: "play", text: "editor.lesson.play", keys: "play", done: () => editor.playing },
    { at: "timeline", text: "editor.lesson.split", keys: "split", done: () => count() > before.count },
    { at: "timeline", text: "editor.lesson.delete", keys: "delete", done: () => count() < before.count },
    { at: "undo", text: "editor.lesson.undo", keys: "undo", done: () => editor.canRedo },
    { at: "export", text: "editor.lesson.export" },
  ];
  // Whoever came from a clip has something on the timeline already.
  const steps = editor.empty ? STEPS : STEPS.slice(1);
  const step = $derived(steps[index]);
  const last = $derived(index === steps.length - 1);

  function begin(next: number) {
    index = next;
    praise = false;
    before = { count: count(), now: editor.now };
  }
  function finish() {
    active = false;
    see(NAME);
  }
  $effect(() => {
    if (!active || praise || !step.done?.()) return;
    praise = true;
    // Long enough to see what it did.
    setTimeout(() => active && begin(index + 1), 900);
  });
  $effect(() => {
    if (ui.exporting && active && last) finish();
  });

  onMount(() => {
    before = { count: count(), now: editor.now };
    const look = () => {
      const box = document.querySelector(`[data-tour="${step.at}"]`)?.getBoundingClientRect() ?? null;
      if (!box || !hole || ["x", "y", "width", "height"].some((side) => box[side as "x"] !== hole![side as "x"])) hole = box;
    };
    look();
    const timer = setInterval(() => active && look(), 200);
    return () => clearInterval(timer);
  });

  const spot = $derived.by(() => {
    if (!hole) return { x: 0, y: 0 };
    const { width, height } = size;
    const clamp = (value: number, most: number) => Math.max(10, Math.min(value, most - 10));
    // Next to a tall thing, otherwise over or under it. Never on it, because it is needed.
    if (hole.height > 260 && hole.right + width + 20 < innerWidth) return { x: hole.right + 14, y: clamp(hole.top + 60, innerHeight - height) };
    const x = clamp(hole.left + Math.min(hole.width / 2, 320) - width / 2, innerWidth - width);
    // Over the play button and the tools, because whoever learns to cut needs both.
    const top = step.at === "timeline" ? Math.min(hole.top, document.querySelector('[data-tour="play"]')?.getBoundingClientRect().top ?? hole.top) : hole.top;
    return { x, y: top - height - 14 > 8 ? top - height - 14 : hole.bottom + 14 };
  });
</script>

{#if active && hole}
  <i class="ring" style:transform="translate({hole.left - PAD}px, {hole.top - PAD}px)" style:width="{hole.width + PAD * 2}px" style:height="{hole.height + PAD * 2}px"></i>
  <div class="bubble" role="dialog" aria-label={t("tour.label")} bind:offsetWidth={size.width} bind:offsetHeight={size.height} style:transform="translate({spot.x}px, {spot.y}px)">
    <div class="row">
      {#if praise}<span class="check"><Icon name="check" size={20} /></span>{/if}
      <p class="grow" aria-live="polite">{t(step.text)}</p>
      {#if step.keys && !praise}<Keys keys={keysOf(step.keys)} />{/if}
    </div>
    <div class="foot">
      <span class="where" role="img" aria-label={t("tour.step", { step: index + 1, total: steps.length })}><Ticks value={(index + 1) / steps.length} height={8} tone="text" /></span>
      <span class="grow"></span>
      {#if !last}<button class="btn bare" onclick={finish}>{t("action.skip")}</button>{/if}
      <button class="btn" onclick={() => (last ? finish() : begin(index + 1))}>{t(last ? "action.done" : "action.next")}</button>
    </div>
  </div>
{/if}

<style>
  .ring {
    position: fixed;
    top: 0;
    left: 0;
    z-index: 40;
    border: 2px solid var(--accent-line);
    border-radius: calc(var(--r1) + 4px);
    pointer-events: none;
    animation: appear var(--slow);
  }
  .bubble {
    position: fixed;
    top: 0;
    left: 0;
    z-index: 41;
    width: 330px;
    padding: 16px 16px 12px;
    border-radius: var(--r2);
    background: var(--card);
    box-shadow: var(--shadow), 0 0 0 1px var(--edge);
    transition: transform var(--slow) var(--ease);
  }
  p {
    text-wrap: pretty;
  }
  .row {
    align-items: flex-start;
  }
  .check {
    color: var(--good);
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 12px;
  }
  .where {
    width: 60px;
  }
</style>
