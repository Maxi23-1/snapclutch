<script lang="ts">
  // Everything on the picture, the highest first. Dragging a line changes the order.
  import Icon, { type IconName } from "../../components/Icon.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { openContextMenu } from "../../lib/menu.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { menuItems } from "../commands";
  import type { Id, Item } from "../sheet";
  import { studio } from "../studio.svelte";

  const ROW = 38;
  const layers = $derived(studio.items.toReversed());
  let naming = $state<Id | null>(null);
  let list = $state<HTMLElement | null>(null);
  /** Where the dragged ones would go in, counted from the top. */
  let gap = $state<number | null>(null);
  let anchor: Id | null = null;
  let scroll = $state(0);
  let height = $state(600);
  /** Only the lines that can be seen, because there may be hundreds. */
  const first = $derived(Math.max(0, Math.floor(scroll / ROW) - 4));
  const shown = $derived(layers.slice(first, first + Math.ceil(height / ROW) + 8));

  const iconOf = (item: Item): IconName => {
    if (item.kind === "stroke") return item.brush === "pen" ? "pencil" : item.brush === "marker" ? "brush" : "highlighter";
    if (item.kind === "shape") return item.form === "ellipse" ? "ellipse" : item.form === "rect" ? "rect" : "polygon";
    if (item.kind === "line") return item.look === "line" ? "ruler" : "arrow";
    return ({ picture: "image", polygon: "polygon", text: "text", step: "step", bubble: "bubble", hide: "pixels", spotlight: "spotlight", magnifier: "magnifier", sticker: "smile" } as const)[item.kind];
  };
  const colourOf = (item: Item) => ("stroke" in item && item.kind !== "picture" ? (item.stroke ?? item.fill) : item.kind === "text" || item.kind === "step" || item.kind === "line" || item.kind === "stroke" ? item.color : null);

  function press(event: PointerEvent, item: Item) {
    if (event.button !== 0 || (event.target as Element).closest("button, input")) return;
    if (event.shiftKey && anchor) {
      const [a, b] = [layers.findIndex((one) => one.id === anchor), layers.findIndex((one) => one.id === item.id)];
      studio.choose(layers.slice(Math.min(a, b), Math.max(a, b) + 1).map((one) => one.id), true);
    } else if (event.ctrlKey || event.metaKey) studio.choose(studio.chosen.has(item.id) ? [...studio.chosen].filter((id) => id !== item.id) : [...studio.chosen, item.id], true);
    else if (!studio.chosen.has(item.id)) studio.choose([item.id]);
    if (studio.tool !== "select") {
      const chosen = studio.chosen;
      studio.use("select");
      studio.choose(chosen, true);
      studio.tab = "layers";
    }
    anchor = item.id;
    const y = event.clientY;
    const move = (event: PointerEvent) => {
      if (gap === null && Math.abs(event.clientY - y) < 5) return;
      const box = list!.getBoundingClientRect();
      gap = Math.max(0, Math.min(layers.length, Math.round((event.clientY - box.top + list!.scrollTop) / ROW)));
    };
    const up = () => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", up);
      if (gap === null) return;
      const [above, below] = [layers.slice(0, gap), layers.slice(gap)].map((part) => part.filter((one) => !studio.chosen.has(one.id)));
      const mine = layers.filter((one) => studio.chosen.has(one.id));
      gap = null;
      studio.change({ ...studio.sheet!, items: [...above, ...mine, ...below].reverse() });
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
  }
  function rename(item: Item, name: string) {
    naming = null;
    if (name.trim() !== studio.nameOf(item)) studio.edit([item.id], (one) => ({ ...one, name: name.trim() }));
  }
</script>

<div class="list" role="listbox" aria-label={t("image.layers")} aria-multiselectable="true" bind:this={list} bind:clientHeight={height} onscroll={(event) => (scroll = event.currentTarget.scrollTop)}>
  <div class="all" style:height="{layers.length * ROW}px">
    {#each shown as item, index (item.id)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class={["layer", { hidden: item.hidden, grouped: item.group }]}
        role="option"
        tabindex="-1"
        aria-selected={studio.chosen.has(item.id)}
        style:transform="translateY({(first + index) * ROW}px)"
        onpointerdown={(event) => press(event, item)}
        ondblclick={() => (naming = item.id)}
        oncontextmenu={(event) => {
          if (!studio.chosen.has(item.id)) studio.choose([item.id]);
          openContextMenu(event, menuItems);
        }}
      >
        <span class="sign" style:color={colourOf(item)}><Icon name={iconOf(item)} size={17} /></span>
        {#if naming === item.id}
          <!-- svelte-ignore a11y_autofocus -->
          <input class="grow" autofocus value={studio.nameOf(item)} maxlength="80" aria-label={t("image.layerName")} onfocus={(event) => event.currentTarget.select()} onblur={(event) => rename(item, event.currentTarget.value)} onkeydown={(event) => (event.stopPropagation(), (event.key === "Enter" || event.key === "Escape") && event.currentTarget.blur())} />
        {:else}<span class="grow cut" dir="auto">{studio.nameOf(item)}</span>{/if}
        <button class={{ on: item.locked }} aria-label={t(item.locked ? "image.unlock" : "image.lock")} aria-pressed={item.locked} {@attach tip(t(item.locked ? "image.unlock" : "image.lock"))} onclick={() => studio.toggle("locked", [item.id])}><Icon name={item.locked ? "lock" : "unlock"} size={15} /></button>
        <button class={{ on: item.hidden }} aria-label={t(item.hidden ? "image.showLayer" : "image.hideLayer")} aria-pressed={item.hidden} {@attach tip(t(item.hidden ? "image.showLayer" : "image.hideLayer"))} onclick={() => studio.toggle("hidden", [item.id])}><Icon name={item.hidden ? "eyeOff" : "eye"} size={15} /></button>
      </div>
    {/each}
    {#if gap !== null}<i class="gap" style:transform="translateY({gap * ROW - 1}px)"></i>{/if}
  </div>
  {#if !layers.length}<p class="dim minor">{t("image.noLayers")}</p>{/if}
</div>

<style>
  .list {
    height: 100%;
    overflow-y: auto;
    scrollbar-gutter: stable;
  }
  .all {
    position: relative;
  }
  .layer {
    position: absolute;
    inset: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 9px;
    height: 36px;
    padding: 0 4px 0 9px;
    border-radius: var(--r1);
    font-weight: 530;
    touch-action: none;
  }
  .layer:hover {
    background: var(--card);
  }
  .layer[aria-selected="true"] {
    background: var(--accent-soft);
  }
  .sign {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 5px;
    background: var(--raised);
    color: var(--dim);
  }
  .grouped .sign {
    margin-inline-start: 12px;
  }
  .hidden .sign,
  .hidden .cut {
    opacity: 0.45;
  }
  button {
    display: grid;
    place-items: center;
    width: 26px;
    height: 30px;
    border-radius: var(--r1);
    color: var(--dim);
    opacity: 0;
  }
  .layer:hover button,
  button.on,
  button:focus-visible {
    opacity: 1;
  }
  button:hover {
    color: var(--text);
  }
  input {
    height: 26px;
    padding: 0 6px;
    border: 0;
    border-radius: 5px;
    background: var(--raised);
    outline: 2px solid var(--accent-line);
    outline-offset: -2px;
    user-select: text;
  }
  .gap {
    position: absolute;
    inset: 0 0 auto;
    height: 2px;
    background: var(--accent-line);
    pointer-events: none;
  }
  p {
    padding: 10px;
  }
</style>
