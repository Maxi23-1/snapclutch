<script lang="ts">
  // The two ways to record, and what each looks like in time: always the last part, or all from one press to the next.
  import Icon from "../components/Icon.svelte";
  import Keys from "../components/Keys.svelte";
  import Segments from "../components/Segments.svelte";
  import type { Action, Settings } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { app } from "../lib/state.svelte";

  type Mode = Settings["mode"];
  let { mode, onchange }: { mode: Mode; onchange: (mode: Mode) => void } = $props();

  const keysOf = (action: Action) => app.settings.hotkeys.find((key) => key.action === action)?.keys ?? "";
  /** When it was ready the last time, for coming back from the other way. */
  let ready = $state<"games" | "always">("games");
  $effect(() => {
    if (mode !== "manual") ready = mode;
  });
  const WAYS = [
    { id: "ready", title: "mode.ready", text: "mode.readyText", action: "clip" },
    { id: "hand", title: "mode.hand", text: "mode.handText", action: "toggleRecording" },
  ] as const;
  const way = $derived(mode === "manual" ? "hand" : "ready");
  const choose = (id: (typeof WAYS)[number]["id"]) => onchange(id === "hand" ? "manual" : ready);

  const COUNT = 46;
  const tall = (at: number) => 5 + Math.abs(Math.sin(at * 12.9898) * 43758.5453) % 1 * 9 + Math.exp(-((at - 31) ** 2) / 22) * 14;
  const isKept = (id: string, at: number) => (id === "ready" ? at >= 22 && at < 38 : at >= 8 && at < 38);

  function onkeydown(event: KeyboardEvent) {
    if (!event.key.startsWith("Arrow")) return;
    event.preventDefault();
    choose(way === "hand" ? "ready" : "hand");
    (event.currentTarget as HTMLElement).querySelectorAll<HTMLElement>(".way")[way === "hand" ? 1 : 0].focus();
  }
</script>

<div class="ways" role="radiogroup" aria-label={t("set.mode")} tabindex="-1" {onkeydown}>
  {#each WAYS as { id, title, text, action } (id)}
    <button class={["way", id]} role="radio" aria-checked={way === id} tabindex={way === id ? 0 : -1} onclick={() => way !== id && choose(id)}>
      <svg viewBox="0 0 {COUNT * 5} 46" aria-hidden="true">
        {#each { length: COUNT } as _, at (at)}
          {#if id === "ready" || isKept(id, at)}<rect class={{ kept: isKept(id, at) }} x={at * 5} y={23 - tall(at) / 2} width="2.4" height={tall(at)} />{:else}<rect class="none" x={at * 5} y="22" width="2.4" height="2" />{/if}
        {/each}
        {#if id === "hand"}<path d="M{8 * 5 - 3} 4V42" />{/if}
        <path d="M{38 * 5 - 1.5} 4V42" />
        {#if id === "ready"}<path class="clasp" d="M{22 * 5 + 5} 5H{22 * 5 - 3}V41h8M{38 * 5 - 8} 5h6.500M{38 * 5 - 8} 41h6.500" />{/if}
      </svg>
      <span class="head"><strong>{t(title)}</strong>{#if keysOf(action)}<Keys keys={keysOf(action)} small />{/if}</span>
      <small class="dim">{t(text)}</small>
    </button>
  {/each}
</div>
{#if way === "ready"}
  <div class="when">
    <span>{t("mode.when")}</span>
    <Segments value={ready} label={t("mode.when")} options={(["games", "always"] as const).map((value) => ({ value, label: t(`mode.${value}`) }))} onchange={(mode) => onchange(mode)} />
  </div>
{/if}
<p class="minor dim"><Icon name="info" size={15} />{t(way === "ready" ? "mode.bothReady" : "mode.bothHand")}</p>

<style>
  .ways {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(230px, 1fr));
    gap: 10px;
  }
  .way {
    display: grid;
    align-content: start;
    gap: 5px;
    padding: 14px 16px 15px;
    border-radius: var(--r2);
    background: var(--raised);
    transition: background var(--quick);
    --kept: var(--accent-fill);
  }
  .way:hover {
    background: var(--hover);
    --key: var(--card);
  }
  .hand {
    --kept: var(--recording);
  }
  [aria-checked="true"],
  [aria-checked="true"]:hover {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 2px var(--accent-line);
  }
  svg {
    display: block;
    width: 100%;
    margin-bottom: 8px;
  }
  rect {
    fill: var(--faint);
    opacity: 0.45;
  }
  .none {
    opacity: 0.3;
  }
  .kept {
    fill: var(--kept);
    opacity: 1;
  }
  path {
    fill: none;
    stroke: var(--text);
    stroke-width: 1.8;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  strong {
    font-size: 15px;
    font-weight: 640;
  }
  small {
    font-size: 13px;
    line-height: 1.4;
    text-wrap: pretty;
  }
  .when {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px 16px;
  }
  p {
    display: flex;
    gap: 8px;
    text-wrap: pretty;
  }
  p :global(svg) {
    margin-top: 2px;
  }
</style>
