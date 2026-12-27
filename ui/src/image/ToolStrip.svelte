<script lang="ts">
  // All tools next to each other. Two columns if the window is not high enough for one.
  import Icon from "../components/Icon.svelte";
  import { t } from "../lib/i18n.svelte";
  import { tip } from "../lib/tip.svelte";
  import { commandOf, keysOf, run, type CommandId } from "./commands";
  import { studio } from "./studio.svelte";
  import type { Tool } from "./styles";

  const GROUPS: Tool[][] = [
    ["select", "area", "lasso", "crop"],
    ["pen", "marker", "highlighter", "eraser"],
    ["arrow", "line", "rect", "ellipse", "polygon", "text"],
    ["step", "bubble", "sticker", "magnifier"],
    ["hide", "spotlight"],
    ["fill", "picker", "cutout"],
  ];
  const needed = (size: number) => GROUPS.flat().length * size + (GROUPS.length - 1) * 9 + 16;
  let height = $state(1000);
</script>

<div class={["strip", { small: height < needed(36), two: height < needed(32) }]} role="toolbar" aria-label={t("image.tools")} aria-orientation="vertical" data-tour="tools" bind:clientHeight={height}>
  {#each GROUPS as tools, index (index)}
    <div class="group">
      {#each tools as tool (tool)}
        {const { icon, label } = $derived(commandOf(tool as CommandId))}
        <button aria-label={t(label)} aria-pressed={studio.tool === tool} {@attach tip(t(label), keysOf(tool as CommandId), "end")} onclick={(event) => (event.currentTarget.blur(), run(tool as CommandId))}><Icon name={icon!} size={19} /></button>
      {/each}
    </div>
  {/each}
</div>

<style>
  .strip {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    width: 48px;
    padding: 8px 0;
    overflow: hidden auto;
    scrollbar-width: none;
    background: var(--chrome);
  }
  .group {
    display: grid;
  }
  .group + .group {
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--line);
  }
  .small button {
    height: 32px;
  }
  .two {
    width: 82px;
  }
  .two button {
    height: 36px;
  }
  .two .group {
    grid-template-columns: 1fr 1fr;
  }
  button {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: var(--r1);
    color: var(--dim);
    transition:
      color var(--quick),
      background var(--quick);
  }
  button:hover {
    color: var(--text);
    background: var(--raised);
  }
  [aria-pressed="true"],
  [aria-pressed="true"]:hover {
    color: var(--on-accent);
    background: var(--accent);
  }
</style>
