<script lang="ts">
  // One setting: its name, what it does, and the control. Knows which games do it differently.
  import type { Snippet } from "svelte";
  import Icon from "../components/Icon.svelte";
  import type { GameInfo } from "../lib/api";
  import type { Sign } from "../lib/colours";
  import { address } from "../lib/bridge";
  import { t, tn } from "../lib/i18n.svelte";
  import { openMenu } from "../lib/menu.svelte";
  import { nav } from "../lib/nav.svelte";
  import type { SettingId } from "./index";

  let {
    id,
    games = [],
    stacked = false,
    note,
    sign,
    children,
    below,
  }: {
    id: SettingId;
    /** Games with a value of their own. */
    games?: GameInfo[];
    /** The control needs the whole width. */
    stacked?: boolean;
    /** What the current value means, such as how much memory it takes. */
    note?: string;
    /** For things that have a colour of their own. */
    sign?: Sign;
    children: Snippet;
    below?: Snippet;
  } = $props();

  const wanted = $derived(nav.now.setting === id);
  const show = (node: HTMLElement) => {
    if (!wanted) return;
    node.scrollIntoView({ block: "center" });
    node.querySelector<HTMLElement>("button, input")?.focus({ preventScroll: true });
  };
</script>

<div class={["setting", { stacked, wanted }]} data-setting={id} {@attach show}>
  <div class="line">
    {#if sign}<span class="tile" style:--tint="var({sign.colour})"><Icon name={sign.icon} /></span>{/if}
    <div class="words">
      <h3>{t(`set.${id}`)}</h3>
      <p class="dim minor">{t(`set.${id}.about`)}{#if note}{" "}<span class="note num">{note}</span>{/if}</p>
      {#if games.length}
        <button class="games" onclick={(event) => openMenu(event, () => games.map((game) => ({ label: game.name, icon: "games", image: game.icon ? address(`icon/${game.id}`) : undefined, run: () => nav.go({ page: "games", game: game.id }) })))}>
          <Icon name="games" size={14} />{tn("settings.overridden", games.length)}
        </button>
      {/if}
    </div>
    {#if !stacked}<div class="control">{@render children()}</div>{/if}
  </div>
  {#if stacked}{@render children()}{/if}
  {@render below?.()}
</div>

<style>
  .setting {
    position: relative;
    display: grid;
    gap: 12px;
    padding: 15px 20px;
  }
  .setting + :global(.setting) {
    border-top: 1px solid var(--line);
  }
  /* Where a search led to. */
  .wanted::before {
    content: "";
    position: absolute;
    inset-block: 8px;
    inset-inline-start: 0;
    width: 3px;
    background: var(--accent-line);
  }
  .line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px 24px;
  }
  .tile {
    margin-inline-end: -10px;
  }
  .words {
    flex: 1 1 230px;
    min-width: 0;
  }
  p {
    max-width: 62ch;
    text-wrap: pretty;
  }
  .note {
    color: var(--accent-text);
  }
  .games > :global(svg) {
    color: var(--accent-text);
  }
  .control {
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 100%;
  }
  .games {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-top: 5px;
    color: var(--dim);
    font-size: 12.5px;
    font-weight: 550;
  }
  .games:hover {
    color: var(--text);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
</style>
