<script lang="ts">
  // Asks where the camera is in the picture, so that it can be put over the game in a tall video.
  import Modal from "../components/Modal.svelte";
  import { address } from "../lib/bridge";
  import { t } from "../lib/i18n.svelte";
  import { editor } from "./editor.svelte";
  import { mediaOf } from "./scene";
  import { ui } from "./ui.svelte";
  import { upright, type Region } from "./upright";

  const media = editor.ground?.clips.map((clip) => mediaOf(clip, editor.media)).find((one) => one && one.width > one.height) ?? null;
  // Most people have it in a lower corner.
  let box = $state.raw({ x: 0.71, y: 0.66, w: 0.27, h: 0.31 });
  let frame = $state<HTMLElement | null>(null);
  const LEAST = 0.06;

  function drag(event: PointerEvent, how: "move" | [number, number]) {
    event.preventDefault();
    event.stopPropagation();
    const node = event.currentTarget as HTMLElement;
    const bounds = frame!.getBoundingClientRect();
    const [x, y, before] = [event.clientX, event.clientY, box];
    const clamp = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));
    const move = (event: PointerEvent) => {
      const [dx, dy] = [(event.clientX - x) / bounds.width, (event.clientY - y) / bounds.height];
      if (how === "move") return void (box = { ...before, x: clamp(before.x + dx, 0, 1 - before.w), y: clamp(before.y + dy, 0, 1 - before.h) });
      const [left, top, right, bottom] = [before.x, before.y, before.x + before.w, before.y + before.h];
      const a = how[0] ? left : clamp(left + dx, 0, right - LEAST);
      const b = how[1] ? top : clamp(top + dy, 0, bottom - LEAST);
      const c = how[0] ? clamp(right + dx, left + LEAST, 1) : right;
      const d = how[1] ? clamp(bottom + dy, top + LEAST, 1) : bottom;
      box = { x: a, y: b, w: c - a, h: d - b };
    };
    node.setPointerCapture(event.pointerId);
    node.addEventListener("pointermove", move);
    node.addEventListener("lostpointercapture", () => node.removeEventListener("pointermove", move), { once: true });
  }
  function done() {
    ui.camera = false;
    const region: Region = [box.x, box.y, 1 - box.x - box.w, 1 - box.y - box.h];
    editor.commit(upright(editor.project!, "camera", editor.media, region, t("editor.camera")));
  }
</script>

<Modal title={t("editor.cameraTitle")} width={680} onclose={() => (ui.camera = false)}>
  <p class="dim">{t("editor.cameraText")}</p>
  <div class="frame" bind:this={frame} dir="ltr" style:aspect-ratio="{media?.width ?? 16} / {media?.height ?? 9}">
    {#if media}<img src={address(`strip/media:${media.id}?count=1&height=360`)} alt="" />{/if}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="box" style:left="{box.x * 100}%" style:top="{box.y * 100}%" style:width="{box.w * 100}%" style:height="{box.h * 100}%" onpointerdown={(event) => drag(event, "move")}>
      {#each [[0, 0], [1, 0], [0, 1], [1, 1]] as corner (corner.join())}<i style:left="{corner[0] * 100}%" style:top="{corner[1] * 100}%" style:cursor={corner[0] === corner[1] ? "nwse-resize" : "nesw-resize"} onpointerdown={(event) => drag(event, corner as [number, number])}></i>{/each}
    </div>
  </div>
  {#snippet footer()}
    <button class="btn" onclick={() => (ui.camera = false)}>{t("action.cancel")}</button>
    <button class="btn main" onclick={done}>{t("editor.cameraDone")}</button>
  {/snippet}
</Modal>

<style>
  .frame {
    position: relative;
    margin-top: 14px;
    border-radius: var(--r1);
    background: #000;
    overflow: hidden;
    touch-action: none;
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .box {
    position: absolute;
    outline: 2px solid var(--accent-line);
    box-shadow: 0 0 0 200vmax rgb(6 7 8 / 0.62);
    cursor: move;
  }
  i {
    position: absolute;
    width: 14px;
    height: 14px;
    margin: -7px;
    border-radius: 4px;
    background: #fff;
    box-shadow: 0 0 0 2px var(--accent-line);
  }
</style>
