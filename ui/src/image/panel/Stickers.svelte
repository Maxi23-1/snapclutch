<script lang="ts">
  // Our own drawings and emoji. A click takes one into the hand, dragging puts it down at once.
  import Panel from "../../editor/panel/Panel.svelte";
  import { t } from "../../lib/i18n.svelte";
  import Sample from "../look/Sample.svelte";
  import { make, type Point } from "../sheet";
  import { DRAWING_NAMES, EMOJI } from "../stickers";
  import { studio } from "../studio.svelte";
  import { sampleOf } from "../styles";
  import { byKey, carry } from "./carry";

  let query = $state("");
  /** Whatever emoji somebody types or pastes. */
  const typed = $derived([...new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(query)].map((one) => one.segment).filter((one) => /\p{Extended_Pictographic}/u.test(one)));

  function add(sign: string, at?: Point) {
    studio.styles = { ...studio.styles, sticker: { ...studio.styles.sticker, sign } };
    if (!at) return studio.use("sticker");
    const item = sampleOf("sticker", studio.styles, studio.unit);
    studio.use("select");
    studio.add({ ...item, id: crypto.randomUUID().slice(0, 13), x: Math.round(at[0] - item.width / 2), y: Math.round(at[1] - item.height / 2) });
  }
  const isOn = (sign: string) => studio.tool === "sticker" && studio.styles.sticker.sign === sign;
</script>

{#snippet sign(sign: string, name: string)}
  <button class={["sign", { on: isOn(sign) }]} aria-label={name} aria-pressed={isOn(sign)} onpointerdown={(event) => carry(event, { picture: "", title: sign.startsWith(":") ? name : sign }, (at) => add(sign, at))} onkeydown={(event) => byKey(event, () => add(sign))}>
    {#if sign.startsWith(":")}<Sample item={make("sticker", { sign, x: 4, y: 4, width: 36, height: 36 })} width={44} height={44} />{:else}{sign}{/if}
  </button>
{/snippet}

<Panel bind:query placeholder={t("image.typeEmoji")}>
  {#if typed.length}<div class="signs">{#each typed as one, index (index)}{@render sign(one, one)}{/each}</div>
  {:else}
    <h3>{t("image.drawings")}</h3>
    <div class="signs">{#each DRAWING_NAMES as name (name)}{@render sign(`:${name}`, t(`image.sticker.${name}`))}{/each}</div>
    {#each Object.entries(EMOJI) as [name, all] (name)}
      <h3>{t(`image.emoji.${name as "faces" | "hands" | "play" | "signs"}`)}</h3>
      <div class="signs">{#each all.split(" ") as one (one)}{@render sign(one, one)}{/each}</div>
    {/each}
  {/if}
</Panel>

<style>
  .signs {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(44px, 1fr));
    gap: 4px;
  }
  .sign {
    display: grid;
    place-items: center;
    height: 44px;
    border-radius: var(--r1);
    font-size: 26px;
    line-height: 1;
    font-family: "Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", sans-serif;
    touch-action: none;
  }
  .sign:hover {
    background: var(--raised);
  }
  .on,
  .on:hover {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1.5px var(--accent-line);
  }
</style>
