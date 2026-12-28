<script lang="ts">
  // One picture of a video, as soon as it can be seen.
  import { momentOf } from "../lib/moments";

  let { src, at }: { /** A whole address. */ src: string; at: number } = $props();

  /** A recording that was just made, or a busy disk, may need longer than one try. */
  const TRIES = 4;

  const show = (node: HTMLCanvasElement) => {
    const [from, time] = [src, at];
    let here = true;
    const watcher = new IntersectionObserver(async ([{ isIntersecting }]) => {
      if (!isIntersecting) return;
      watcher.disconnect();
      let picture: ImageBitmap | null = null;
      for (let left = TRIES; left && here && !picture; left--) picture = await momentOf(from, time, () => here);
      if (!picture || !here) return;
      [node.width, node.height] = [picture.width, picture.height];
      node.getContext("2d")!.drawImage(picture, 0, 0);
      node.style.opacity = "1";
    });
    watcher.observe(node);
    return () => {
      here = false;
      watcher.disconnect();
    };
  };
</script>

<canvas width="16" height="9" {@attach show}></canvas>

<style>
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity var(--quick);
  }
</style>
