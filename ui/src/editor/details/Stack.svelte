<script lang="ts" generics="T extends { kind: string; enabled: boolean }">
  // A row of effects, each working on what the one before made. They are dragged into another order,
  // switched off to compare, and opened to change their numbers.
  import type { Snippet } from "svelte";
  import Icon from "../../components/Icon.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { openContextMenu } from "../../lib/menu.svelte";
  import { tip } from "../../lib/tip.svelte";

  let {
    items,
    nameOf,
    open = $bindable(null),
    onchange,
    body,
  }: {
    items: T[];
    nameOf: (item: T) => string;
    /** The one whose numbers are shown. */
    open?: number | null;
    onchange: (items: T[]) => void;
    body: Snippet<[T, number]>;
  } = $props();

  let list = $state<HTMLElement | null>(null);
  let held = $state<{ from: number; to: number; y: number } | null>(null);

  function drag(event: PointerEvent, from: number) {
    if (event.button !== 0) return;
    event.preventDefault();
    const node = event.currentTarget as HTMLElement;
    const heads = [...list!.children].map((row) => row.getBoundingClientRect());
    const start = event.clientY;
    const move = (event: PointerEvent) => {
      const y = event.clientY - start;
      const middle = heads[from].top + 18 + y;
      let to = heads.findIndex((box) => middle < box.top + box.height / 2);
      if (to < 0) to = heads.length;
      held = { from, to: to > from ? to - 1 : to, y };
    };
    const up = () => {
      node.removeEventListener("pointermove", move);
      const { to } = held ?? { to: from };
      held = null;
      if (to === from) return;
      if (open === from) open = to;
      onchange(items.toSpliced(from, 1).toSpliced(to, 0, items[from]));
    };
    node.setPointerCapture(event.pointerId);
    node.addEventListener("pointermove", move);
    node.addEventListener("lostpointercapture", up, { once: true });
  }
  function byKey(event: KeyboardEvent, from: number) {
    const to = from + ({ ArrowUp: -1, ArrowDown: 1 }[event.key] ?? 0);
    if (to === from || to < 0 || to >= items.length) return;
    event.preventDefault();
    event.stopPropagation();
    if (open === from) open = to;
    onchange(items.toSpliced(from, 1).toSpliced(to, 0, items[from]));
  }
  function remove(index: number) {
    if (open !== null) open = open === index ? null : open > index ? open - 1 : open;
    onchange(items.toSpliced(index, 1));
  }
</script>

<ul bind:this={list}>
  {#each items as item, index (index)}
    <li class={{ open: open === index, off: !item.enabled, held: held?.from === index, before: held && held.to === index && held.to < held.from, after: held && held.to === index && held.to > held.from }} style:transform={held?.from === index ? `translateY(${held.y}px)` : undefined}>
      <div class="head" role="group" aria-label={nameOf(item)} oncontextmenu={(event) => openContextMenu(event, () => [
        { label: t("editor.duplicate"), icon: "duplicate", run: () => onchange(items.toSpliced(index + 1, 0, structuredClone(item))) },
        { label: t("action.remove"), icon: "trash", danger: true, run: () => remove(index) },
      ])}>
        <button class="grip" aria-label={t("editor.moveEffect", { name: nameOf(item) })} onpointerdown={(event) => drag(event, index)} onkeydown={(event) => byKey(event, index)}><Icon name="drag" size={15} /></button>
        <button class="name cut" aria-expanded={open === index} onclick={() => (open = open === index ? null : index)}>{nameOf(item)}</button>
        <button class="small" aria-label={item.enabled ? t("editor.switchOff") : t("editor.switchOn")} aria-pressed={item.enabled} {@attach tip(item.enabled ? t("editor.switchOff") : t("editor.switchOn"))} onclick={() => onchange(items.with(index, { ...item, enabled: !item.enabled }))}><Icon name={item.enabled ? "eye" : "eyeOff"} size={16} /></button>
        <button class="small gone" aria-label={t("action.remove")} {@attach tip(t("action.remove"))} onclick={() => remove(index)}><Icon name="close" size={15} /></button>
      </div>
      {#if open === index}<div class="in">{@render body(item, index)}</div>{/if}
    </li>
  {/each}
</ul>

<style>
  ul {
    display: grid;
    gap: 4px;
  }
  li {
    position: relative;
    border-radius: var(--r1);
    background: var(--card);
  }
  .held {
    z-index: 1;
    background: var(--raised);
    box-shadow: var(--shadow);
  }
  .before::before,
  .after::after {
    content: "";
    position: absolute;
    inset: -4px 0 auto;
    height: 2px;
    border-radius: 1px;
    background: var(--accent-line);
  }
  .after::after {
    inset: auto 0 -4px;
  }
  .head {
    display: flex;
    align-items: center;
    height: 36px;
    padding-inline-end: 4px;
  }
  .grip {
    display: grid;
    place-items: center;
    width: 26px;
    height: 100%;
    color: var(--faint);
    cursor: grab;
    touch-action: none;
  }
  .name {
    flex: 1;
    min-width: 0;
    height: 100%;
    font-size: 14px;
    font-weight: 600;
  }
  .off .name {
    color: var(--faint);
    font-weight: 500;
  }
  .small {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 6px;
    color: var(--faint);
  }
  .small:hover,
  .grip:hover {
    color: var(--text);
  }
  .small:hover {
    background: var(--raised);
  }
  .in {
    padding: 0 12px 10px;
  }
</style>
