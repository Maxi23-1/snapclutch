<script lang="ts">
  import { closeMenu, menu, type MenuItem } from "../lib/menu.svelte";
  import { placed } from "../lib/place";
  import Icon from "./Icon.svelte";

  let trail = $state.raw<MenuItem[]>([]);
  let list = $state<HTMLElement | null>(null);
  const items = $derived.by(() => {
    const inner = trail.at(-1)?.items;
    return (typeof inner === "function" ? inner() : inner) ?? menu.open?.items() ?? [];
  });

  $effect(() => {
    if (menu.open) trail = [];
  });
  $effect(() => {
    void trail;
    const chosen = list?.querySelector<HTMLElement>('[aria-checked="true"]');
    (chosen ?? list?.querySelector<HTMLElement>("button"))?.focus();
  });

  function choose(item: MenuItem) {
    if (item.items) return void (trail = [...trail, item]);
    if (!item.stay) closeMenu();
    item.run?.();
  }

  let typed = "";
  let typedAt = 0;

  function onkeydown(event: KeyboardEvent) {
    const buttons = [...(list?.querySelectorAll<HTMLElement>("button:enabled") ?? [])];
    const at = buttons.indexOf(document.activeElement as HTMLElement);
    if (event.key === "ArrowDown") buttons[(at + 1) % buttons.length]?.focus();
    else if (event.key === "ArrowUp") buttons.at(at - 1)?.focus();
    else if (event.key === "Home") buttons[0]?.focus();
    else if (event.key === "End") buttons.at(-1)?.focus();
    else if (event.key === "ArrowRight" && buttons[at]?.ariaHasPopup) buttons[at].click();
    else if (event.key === "ArrowLeft" && trail.length) trail = trail.slice(0, -1);
    else if (event.key === "Escape" || event.key === "Tab") closeMenu();
    else if (event.key.length === 1 && event.key !== " ") {
      // Typing goes to the first line that starts like this.
      typed = (event.timeStamp - typedAt < 700 ? typed : "") + event.key.toLowerCase();
      typedAt = event.timeStamp;
      buttons.find((button) => button.textContent?.trim().toLowerCase().startsWith(typed))?.focus();
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }

  /**
   * An open dialog covers everything outside of it and takes its clicks away, so the menu moves into
   * the dialog it was opened from. As a popover it is drawn over everything and never cut off.
   */
  function float(node: HTMLElement) {
    (menu.open?.opener?.closest("dialog") ?? document.body).append(node);
    node.showPopover();
    return () => node.remove();
  }
</script>

{#if menu.open}
  {#key menu.open}
    <div class="menu-layer" popover="manual" {@attach float}>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="veil" onpointerdown={closeMenu} oncontextmenu={(event) => (event.preventDefault(), closeMenu())}></div>
      <div
        class="menu"
        role="menu"
        tabindex="-1"
        bind:this={list}
        {@attach placed(() => menu.open!.anchor, { end: menu.open.end })}
        {onkeydown}
        style:min-width="{Math.max(200, menu.open.minWidth)}px"
      >
        {#if trail.length}
          <button class="back" role="menuitem" onclick={() => (trail = trail.slice(0, -1))}>
            <span class="mirror"><Icon name="back" size={16} /></span>{trail.at(-1)!.label}
          </button>
          <hr />
        {/if}
        <!-- Not keyed by label, because two albums may share a name. -->
        {#each items as item, at (at)}
          {#if item.divided}<hr />{/if}
          <button
            class={{ danger: item.danger }}
            style:--sign={item.colour && `var(${item.colour})`}
            role={item.checked === undefined ? "menuitem" : "menuitemcheckbox"}
            aria-checked={item.checked}
            aria-haspopup={item.items ? "menu" : undefined}
            disabled={item.disabled}
            onpointerenter={(event) => event.currentTarget.focus({ preventScroll: true })}
            onclick={() => choose(item)}
          >
            {#if item.image}<img src={item.image} alt="" width="18" height="18" />
            {:else if item.icon}<Icon name={item.icon} />{/if}
            <span class="grow cut">{item.label}</span>
            {#if item.note}<span class="note">{item.note}</span>{/if}
            {#if item.checked}<Icon name="check" size={16} />{/if}
            {#if item.items}<span class="mirror note"><Icon name="forward" size={14} /></span>{/if}
          </button>
        {/each}
      </div>
    </div>
  {/key}
{/if}

<style>
  .menu-layer {
    position: fixed;
    inset: 0;
    width: auto;
    height: auto;
    margin: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text);
    overflow: visible;
  }
  .veil {
    position: fixed;
    inset: 0;
  }
  .menu {
    position: fixed;
    max-width: min(340px, calc(100vw - 16px));
    max-height: min(560px, calc(100vh - 16px));
    overflow: auto;
    padding: 5px;
    border-radius: var(--r2);
    background: var(--card);
    box-shadow: var(--shadow), 0 0 0 1px var(--line);
    animation: appear 0.09s;
    outline: none;
  }
  button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: var(--row);
    padding: 0 9px;
    border-radius: var(--r1);
    font-weight: 500;
  }
  button :global(svg) {
    color: var(--dim);
  }
  button > :global(svg:first-child) {
    color: var(--sign, var(--dim));
  }
  [aria-checked="true"] > :global(svg:last-child) {
    color: var(--accent-text);
  }
  button:focus {
    background: var(--hover);
    outline: none;
  }
  button:disabled {
    opacity: 0.4;
  }
  .danger,
  .danger > :global(svg:first-child) {
    color: var(--bad);
  }
  img {
    border-radius: 4px;
  }
  .note {
    flex: none;
    margin-inline-start: 12px;
    color: var(--faint);
    font-size: 12.5px;
  }
  .back {
    color: var(--dim);
  }
  hr {
    margin: 5px 9px;
    border: 0;
    border-top: 1px solid var(--line);
  }
</style>
