<script lang="ts">
  // One item, drawn small.
  import { drawItem, type Pen } from "../draw";
  import type { Item } from "../sheet";
  import { studio } from "../studio.svelte";

  let { item, width = 58, height = 42 }: { item: Item; width?: number; height?: number } = $props();

  const show = (node: HTMLCanvasElement) => {
    const by = Math.max(1, devicePixelRatio);
    [node.width, node.height] = [width * by, height * by];
    const pen = node.getContext("2d")!;
    pen.scale(by, by);
    drawItem(pen as unknown as Pen, item, studio.pictures);
  };
</script>

<canvas style:width="{width}px" style:height="{height}px" {@attach show}></canvas>
