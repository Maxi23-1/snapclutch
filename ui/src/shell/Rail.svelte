<script lang="ts">
  import type { IconName } from "../components/Icon.svelte";
  import Icon from "../components/Icon.svelte";
  import { t } from "../lib/i18n.svelte";
  import { commandName } from "../lib/keys";
  import { nav, type Page } from "../lib/nav.svelte";
  import { tip } from "../lib/tip.svelte";

  const PAGES: [Page, IconName][] = [
    ["library", "library"],
    ["editor", "editor"],
    ["image", "brush"],
    ["games", "games"],
    ["discover", "discover"],
    ["settings", "settings"],
  ];
</script>

<nav aria-label={t("shell.pages")}>
  {#each PAGES as [page, icon], at (page)}
    {const name = $derived(t(`page.${page}`))}
    <button
      class={{ last: page === "settings" }}
      aria-label={name}
      aria-current={nav.now.page === page ? "page" : undefined}
      data-tour="rail.{page}"
      {@attach tip(name, `${commandName()}+Digit${at + 1}`, "end")}
      onclick={() => nav.open(page)}
    >
      <Icon name={icon} size={21} />
    </button>
  {/each}
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 6px 0 12px;
  }
  button {
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    border-radius: var(--r2);
    color: var(--faint);
    transition:
      color var(--quick),
      background var(--quick);
  }
  button:hover {
    color: var(--text);
  }
  [aria-current] {
    position: relative;
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  [aria-current]::before {
    content: "";
    position: absolute;
    inset-inline-start: -9px;
    width: 3px;
    height: 20px;
    border-start-end-radius: 3px;
    border-end-end-radius: 3px;
    background: var(--accent-fill);
  }
  .last {
    margin-top: auto;
  }
</style>
