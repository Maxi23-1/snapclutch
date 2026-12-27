<script module lang="ts">
  /** Seen on any screenshot, and far enough apart from each other. */
  export const USUAL = ["#ff3b30", "#ff9500", "#ffd60a", "#34c759", "#0a84ff", "#8e5cff", "#ff3d8b", "#ffffff", "#101113"];
</script>

<script lang="ts">
  // A colour to choose: the usual ones, those used before, any other, and none if that makes sense.
  import Icon from "../../components/Icon.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { studio } from "../studio.svelte";

  let { label, value, none = false, onchange }: { label: string; value: string | null; none?: boolean; onchange: (color: string | null, done: boolean) => void } = $props();
  const recent = $derived(studio.colours.filter((color) => !USUAL.includes(color)).slice(0, none ? 11 : 10));
  const own = $derived(value !== null && !USUAL.includes(value) && !recent.includes(value));
</script>

<div class="colour">
  <span class="name">{label}</span>
  <div class={["dots", { none }]} role="radiogroup" aria-label={label}>
    {#each USUAL as color (color)}<button role="radio" aria-checked={value === color} aria-label={color} style:background={color} onclick={() => onchange(color, true)}></button>{/each}
    {#if none}<button class="empty" role="radio" aria-checked={value === null} aria-label={t("image.noColour")} {@attach tip(t("image.noColour"))} onclick={() => onchange(null, true)}></button>{/if}
    {#each recent as color (color)}<button role="radio" aria-checked={value === color} aria-label={color} style:background={color} onclick={() => onchange(color, true)}></button>{/each}
    <label class={{ own }} style:background={own ? value : undefined} {@attach tip(t("image.otherColour"))}>
      {#if !own}<Icon name="plus" size={13} />{/if}
      <input type="color" value={value ?? "#ff3b30"} aria-label="{label}: {t('image.otherColour')}" oninput={(event) => onchange(event.currentTarget.value, false)} onchange={(event) => (onchange(event.currentTarget.value, true), studio.used(event.currentTarget.value))} />
    </label>
  </div>
</div>

<style>
  .colour {
    display: grid;
    gap: 7px;
    padding: 6px 0 10px;
    font-size: 14px;
  }
  .name {
    color: var(--dim);
  }
  .dots {
    display: grid;
    grid-template-columns: repeat(10, 1fr);
    gap: 7px 5px;
    max-width: 268px;
  }
  button,
  label {
    position: relative;
    display: grid;
    place-items: center;
    aspect-ratio: 1;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px var(--edge);
    transition: transform var(--quick) var(--ease);
  }
  button:hover,
  label:hover {
    transform: scale(1.12);
  }
  [aria-checked="true"],
  .own {
    box-shadow:
      0 0 0 2px var(--chrome),
      0 0 0 4px var(--text);
  }
  .dots.none {
    grid-template-columns: repeat(11, 1fr);
    gap: 6px 5px;
  }
  .empty {
    background: linear-gradient(to top right, transparent calc(50% - 1px), var(--bad) calc(50% - 1px) calc(50% + 1px), transparent calc(50% + 1px)), var(--raised);
  }
  label {
    background: var(--raised);
    color: var(--dim);
  }
  label:focus-within {
    outline: 2px solid var(--accent-line);
    outline-offset: 2px;
  }
  input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
  }
</style>
