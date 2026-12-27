<script lang="ts">
  // A number that can change over time. The diamond sets a key at the cursor. From then on every change of
  // the number makes the picture move there.
  import Icon from "../../components/Icon.svelte";
  import type { Animated } from "../../lib/api";
  import { t } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tip.svelte";
  import * as edit from "../edit";
  import { editor } from "../editor.svelte";
  import { valueAt } from "../scene";
  import Amount from "./Amount.svelte";
  import Curve from "./Curve.svelte";

  let {
    label,
    animated,
    start,
    length,
    onchange,
    ...rest
  }: {
    label: string;
    animated: Animated;
    /** Of the clip it belongs to. */
    start: number;
    length: number;
    min: number;
    max: number;
    step?: number;
    log?: boolean;
    unit?: string;
    times?: number;
    reset?: number;
    /** `change` is done on every selected clip that has this number, each at its own time. */
    onchange: (change: (animated: Animated, at: number) => Animated, done: boolean) => void;
  } = $props();

  let open = $state(false);
  const at = $derived(Math.min(length, Math.max(0, editor.now - start)));
  const value = $derived(valueAt(animated, at));
  const here = $derived(edit.keyNear(animated, at, 0.5 / editor.fps));

  function toggle() {
    onchange((animated, at) => {
      const index = edit.keyNear(animated, at, 0.5 / editor.fps);
      return here >= 0 ? (index >= 0 ? edit.dropKey(animated, index) : animated) : index >= 0 ? animated : edit.addKey(animated, at);
    }, true);
  }
</script>

<Amount {label} {value} {...rest} oninput={(value, done) => onchange((animated, at) => edit.setValue(animated, at, value), done)}>
  {#snippet end()}
    {#if animated.keys.length}<button class={["sign", { open }]} aria-label={t("editor.curve")} aria-expanded={open} {@attach tip(t("editor.curve"))} onclick={() => (open = !open)}><Icon name="line" size={15} /></button>{/if}
    <button class={["sign", { on: here >= 0, some: animated.keys.length }]} aria-label={here >= 0 ? t("editor.removeKey") : t("editor.setKey")} aria-pressed={here >= 0} {@attach tip(here >= 0 ? t("editor.removeKey") : t("editor.setKey"))} onclick={toggle}><Icon name={here >= 0 ? "keyFull" : "key"} size={14} /></button>
  {/snippet}
</Amount>
{#if open && animated.keys.length}<Curve {label} {animated} {start} {length} low={rest.min} high={rest.max} onchange={(next, done) => onchange((one) => (one === animated || one.keys.length === animated.keys.length ? next : one), done)} />{/if}

<style>
  .sign {
    display: grid;
    place-items: center;
    width: 22px;
    height: 24px;
    border-radius: 5px;
    color: var(--faint);
  }
  .sign:last-of-type {
    margin-inline-end: -5px;
  }
  .sign:first-of-type {
    margin-inline-start: 8px;
  }
  .sign + .sign {
    margin-inline-start: 0;
  }
  .sign:hover,
  .open {
    background: var(--raised);
    color: var(--text);
  }
  .some {
    color: var(--text);
  }
  .on {
    color: var(--accent-text);
  }
</style>
