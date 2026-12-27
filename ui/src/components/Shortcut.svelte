<script lang="ts">
  // Shows a shortcut and takes a new one: click it, then press the keys.
  import { call } from "../lib/bridge";
  import { t } from "../lib/i18n.svelte";
  import { fromKeyboard, fromMouse, keyParts } from "../lib/keys";
  import Icon from "./Icon.svelte";
  import Keys from "./Keys.svelte";

  let { keys, label, big = false, onchange }: { keys: string; label: string; big?: boolean; onchange: (keys: string) => void } = $props();

  let listening = $state(false);

  function listen(on: boolean) {
    listening = on;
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
    if (event.code === "Escape") return listen(false);
    if (event.code === "Backspace") return finish("");
    const next = fromKeyboard(event);
    if (next) finish(next);
  }
  function onmousedown(event: MouseEvent) {
    const next = listening ? fromMouse(event) : null;
    if (!next) return;
    event.preventDefault();
    finish(next);
  }
</script>

<svelte:window onkeydowncapture={onkeydown} onmousedowncapture={onmousedown} />

<div class={["shortcut", { listening, big }]}>
  <button class="grow value" aria-label="{label}: {keys ? keyParts(keys).join(' ') : t('hotkey.none')}" onclick={() => listen(!listening)} onblur={() => listening && listen(false)}>
    {#if listening}<span class="cut">{t("hotkey.press")}</span>
    {:else if keys}<Keys {keys} />
    {:else}<span class="faint cut">{t("hotkey.set")}</span>{/if}
  </button>
  {#if keys && !listening && !big}<button class="clear" aria-label={t("hotkey.clear")} onclick={() => onchange("")}><Icon name="close" size={13} /></button>{/if}
</div>

<style>
  .shortcut {
    display: flex;
    align-items: center;
    min-width: 132px;
    height: var(--control);
    border-radius: var(--r1);
    background: var(--raised);
    --key: var(--card);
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
    font-weight: 580;
  }
  .big {
    height: 52px;
  }
  .big .value {
    justify-content: center;
  }
  .listening,
  .listening:hover {
    background: var(--accent);
    color: var(--on-accent);
  }
  .clear {
    display: grid;
    place-items: center;
    width: 28px;
    height: 100%;
    color: var(--faint);
  }
  .clear:hover {
    color: var(--text);
  }
</style>
