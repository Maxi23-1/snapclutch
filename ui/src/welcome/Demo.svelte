<script lang="ts">
  // What the app does, to try out: time runs by, and a key catches the last part of it.
  import { onMount } from "svelte";
  import Keys from "../components/Keys.svelte";
  import { t } from "../lib/i18n.svelte";
  import { fromKeyboard } from "../lib/keys";
  import { app } from "../lib/state.svelte";

  const STEP = 7;
  const WIDE = 3;
  /** Marks that one clip reaches back. */
  const REACH = 34;
  const SPEED = 9;
  const keys = $derived(app.settings.hotkeys.find((key) => key.action === "clip")?.keys || "F8");

  let canvas = $state<HTMLCanvasElement | null>(null);
  let width = $state(0);
  let caught = $state.raw<{ id: number; marks: number[] }[]>([]);
  let pressed = $state(false);
  let snap = 0;
  let now = 0;

  /** How much happens at a moment: mostly little, and now and then something worth keeping. */
  function mark(n: number): number {
    const noise = Math.abs(Math.sin(n * 12.9898) * 43758.5453) % 1;
    const moment = Math.exp(-(((((n % 46) + 46) % 46) - 23) ** 2) / 34);
    return Math.min(1, 0.1 + noise * 0.16 + moment * (0.55 + noise * 0.4));
  }

  const HIGH = 96;
  function draw() {
    if (!canvas || !width) return;
    const ratio = devicePixelRatio;
    if (canvas.width !== Math.round(width * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = HIGH * ratio;
    }
    const pen = canvas.getContext("2d")!;
    const colour = (name: string) => getComputedStyle(canvas!).getPropertyValue(name);
    pen.setTransform(ratio, 0, 0, ratio, 0, 0);
    pen.clearRect(0, 0, width, HIGH);
    const head = width - 26;
    const [past, held, lit] = [colour("--hover"), colour("--accent-fill"), colour("--accent-line")];
    const flash = Math.max(0, 1 - (performance.now() - snap) / 420);
    const first = Math.floor(now);
    for (let i = 0; i * STEP < head + STEP; i++) {
      const n = first - i;
      const x = head - (now - n) * STEP;
      const inside = i < REACH;
      const tall = mark(n) * (HIGH - 26) * (inside ? 1 + flash * 0.12 : 1);
      pen.globalAlpha = inside ? 1 : Math.max(0, 1 - (i - REACH) / 60);
      pen.fillStyle = inside ? held : past;
      pen.fillRect(x, (HIGH - tall) / 2, WIDE, tall);
    }
    if (flash > 0) {
      // A light over what was caught.
      pen.globalAlpha = flash * 0.35;
      pen.fillStyle = lit;
      pen.fillRect(head - REACH * STEP - 4, 5, REACH * STEP + 12, HIGH - 10);
    }
    pen.globalAlpha = 1;
    // The two halves of the clasp. They close when the key goes down.
    const squeeze = Math.sin(flash * Math.PI) * 10;
    const [left, right] = [head - REACH * STEP - 8 + squeeze, head + 13 - squeeze];
    pen.strokeStyle = lit;
    pen.lineWidth = 3;
    for (const [x, way] of [[left, 1], [right, -1]]) {
      pen.beginPath();
      pen.moveTo(x + way * 12, 5);
      pen.lineTo(x, 5);
      pen.lineTo(x, HIGH - 5);
      pen.lineTo(x + way * 12, HIGH - 5);
      pen.stroke();
    }
  }

  onMount(() => {
    const calm = !app.settings.animations || matchMedia("(prefers-reduced-motion: reduce)").matches;
    let frame = 0;
    let last = performance.now();
    now = 30;
    const step = (time: number) => {
      now += ((time - last) / 1000) * SPEED;
      last = time;
      draw();
      frame = requestAnimationFrame(step);
    };
    // Without movement it jumps on a little every second.
    const timer = calm ? setInterval(() => ((now += 4), draw()), 1000) : undefined;
    if (calm) requestAnimationFrame(draw);
    else frame = requestAnimationFrame(step);
    return () => {
      cancelAnimationFrame(frame);
      clearInterval(timer);
    };
  });

  let next = 1;
  function save() {
    snap = performance.now();
    pressed = true;
    setTimeout(() => (pressed = false), 160);
    const first = Math.floor(now);
    const marks = Array.from({ length: REACH }, (_, i) => mark(first - REACH + 1 + i));
    caught = [{ id: next++, marks }, ...caught].slice(0, 3);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.repeat || fromKeyboard(event) !== keys) return;
    event.preventDefault();
    save();
  }
</script>

<svelte:window {onkeydown} />

<div class="demo">
  <div class="run" dir="ltr" bind:clientWidth={width}><canvas bind:this={canvas} style:height="{HIGH}px" aria-hidden="true"></canvas></div>
  <button onclick={save} aria-label={t("welcome.try", { key: keys })}>
    <Keys {keys} down={pressed} />
    <span>{caught.length ? t("welcome.caught") : t("welcome.tryClick")}</span>
  </button>
  <ul dir="ltr">
    {#each [0, 1, 2] as place (caught[place]?.id ?? `empty ${place}`)}
      <li class={{ full: caught[place] }}>
        {#if caught[place]}<svg viewBox="0 0 {REACH * 4} 40" preserveAspectRatio="none" aria-hidden="true">{#each caught[place].marks as tall, i (i)}<rect x={i * 4} y={20 - tall * 17} width="2" height={tall * 34} />{/each}</svg>{/if}
      </li>
    {/each}
  </ul>
</div>

<style>
  .demo {
    display: grid;
    justify-items: center;
    gap: 18px;
    width: 100%;
    padding: 26px 26px 22px;
    border-radius: var(--r3);
    background: var(--stage);
  }
  .run {
    width: 100%;
  }
  canvas {
    display: block;
    width: 100%;
  }
  button {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 6px 14px;
    border-radius: var(--r2);
    color: var(--dim);
  }
  button :global(.keys) {
    transform: scale(1.35);
    transform-origin: center right;
  }
  button:hover {
    color: var(--text);
    --key: var(--hover);
  }
  ul {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 12px;
    width: 100%;
  }
  li {
    height: 58px;
    padding: 9px 12px;
    border-radius: var(--r2);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .full {
    background: var(--accent-soft);
    box-shadow: none;
    animation: land var(--slow) var(--ease);
  }
  @keyframes land {
    from {
      opacity: 0;
      transform: translateY(-34px) scale(1.12);
    }
  }
  svg {
    display: block;
    width: 100%;
    height: 100%;
    fill: var(--accent-fill);
  }
</style>
