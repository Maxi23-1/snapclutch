<script lang="ts">
  // Shows a shortcut and takes a new one: click it, then press the keys. Several can be held at once, and it is
  // done as soon as one of them is let go.
  import { call } from "../lib/bridge";
  import { t } from "../lib/i18n.svelte";
  import { Chord } from "../lib/chord";
  import { keyParts } from "../lib/keys";
  import Keys from "./Keys.svelte";

  let { keys, label, big = false, onchange }: { keys: string; label: string; big?: boolean; onchange: (keys: string) => void } = $props();

  let listening = $state(false);
  let chord = new Chord();
  /** What is held right now. */
  let held = $state("");

  function listen(on: boolean) {
    listening = on;
    chord = new Chord();
    held = "";
    // Otherwise pressing a key that is already taken would do what it does.
    call("suspend_hotkeys", { on }).catch(() => {});
  }
  function finish(next: string) {
    listen(false);
    onchange(next);
  }

  function onkeydown(event: KeyboardEvent) {
    if (!listening) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
    // By themselves these two are for taking it back and for having no shortcut.
    if (!held && event.code === "Escape") return listen(false);
    if (!held && event.code === "Backspace") return finish("");
    chord.press(event);
    held = chord.keys;
  }
  function onkeyup(event: KeyboardEvent) {
    if (!listening) return;
    event.preventDefault();
    event.stopPropagation();
    if (chord.isFull) return finish(chord.keys);
    chord.release(event);
    held = chord.keys;
  }
  function onmousedown(event: MouseEvent) {
    // Left and right have work to do.
    if (!listening || event.button === 0 || event.button === 2) return;
    event.preventDefault();
    chord.press(event);
    held = chord.keys;
  }
  function onmouseup(event: MouseEvent) {
    if (!listening || event.button === 0 || event.button === 2) return;
    event.preventDefault();
    // Side buttons would go back a page.
    event.stopPropagation();
    if (chord.isFull) finish(chord.keys);
  }
</script>

<svelte:window onkeydowncapture={onkeydown} onkeyupcapture={onkeyup} onmousedowncapture={onmousedown} onmouseupcapture={onmouseup} />

<div class={["shortcut", { listening, big }]}>
  <button class="grow value" aria-label="{label}: {keys ? keyParts(keys).join(' ') : t('hotkey.none')}" onclick={() => listen(!listening)} onblur={() => listening && listen(false)}>
    {#if held}<Keys keys={held} />
    {:else if listening}<span class="cut">{t("hotkey.press")}</span>
    {:else if keys}<Keys {keys} />
    {:else}<span class="faint cut">{t("hotkey.set")}</span>{/if}
  </button>
</div>

<style>
  .shortcut {
    display: flex;
    align-items: center;
    min-width: 132px;
    height: var(--control);
    border-radius: var(--r1);
    background: var(--raised);
    --key: var(--hover);
    transition: background var(--quick);
  }
  .shortcut:hover {
    background: var(--hover);
  }
  .value {
    display: flex;
    align-items: center;
    height: 100%;
    padding: 0 10px;
    border-radius: inherit;
    font-weight: 550;
  }
  .big {
    height: 52px;
  }
  .big .value {
    justify-content: center;
  }
  .big :global(.keys) {
    transform: scale(1.3);
  }
  .listening,
  .listening:hover {
    background: var(--accent);
    color: var(--on-accent);
    --edge: color-mix(in srgb, var(--on-accent) 24%, transparent);
    --key: color-mix(in srgb, var(--on-accent) 13%, transparent);
  }
</style>
