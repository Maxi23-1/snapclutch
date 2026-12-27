<script lang="ts">
  // The playhead. It has a component to itself because it moves in every frame, and nothing else on the
  // timeline should have to be looked at for that.
  import { RULER } from "./draw";
  import { editor } from "./editor.svelte";

  const { view } = editor;
  const x = $derived(Math.min(view.width + 20, Math.max(-20, (editor.now - view.from) * view.scale)));
</script>

<div style:transform="translateX({x}px)" aria-hidden="true"><svg width="13" height={RULER} viewBox="0 0 13 {RULER}"><path d="M1.500 {RULER - 21}h10v10.500l-5 5-5-5z" /></svg></div>

<style>
  div {
    position: absolute;
    top: 0;
    bottom: 0;
    left: -0.75px;
    width: 1.5px;
    background: linear-gradient(transparent 14px, var(--accent-line) 14px);
    pointer-events: none;
    will-change: transform;
  }
  svg {
    position: absolute;
    left: -5.75px;
    top: 0;
    fill: var(--accent-line);
  }
</style>
