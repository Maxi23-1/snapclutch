<script lang="ts">
  // The editor: what can be added on the left, the picture in the middle, what is selected on the right, and
  // the timeline below.
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import { forgetWhenDone } from "../lib/actions";
  import { finder, isLink } from "../lib/finder.svelte";
  import { percent } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { isTyping } from "../lib/keys";
  import { menu as menus, type MenuItem } from "../lib/menu.svelte";
  import { sheets } from "../lib/sheets.svelte";
  import { app } from "../lib/state.svelte";
  import { tip } from "../lib/tip.svelte";
  import Camera from "./Camera.svelte";
  import { canRun, commandFor, item, keysOf, listed, pick, repeats, run } from "./commands";
  import Details from "./details/Details.svelte";
  import * as edit from "./edit";
  import { editor } from "./editor.svelte";
  import Export from "./Export.svelte";
  import { closeFonts, openFonts } from "./fonts";
  import Lesson from "./Lesson.svelte";
  import Side from "./panel/Side.svelte";
  import Preview from "./Preview.svelte";
  import Timeline from "./Timeline.svelte";
  import Tools from "./Tools.svelte";
  import { ui } from "./ui.svelte";

  let name = $state<HTMLInputElement | null>(null);

  onMount(() => {
    openFonts();
    editor.open();
    app.commands = listed;
    app.dropper = (event) => {
      if (event.type === "leave") return void (editor.carried = null);
      if (event.type === "over") return void (editor.carried = { title: t("editor.files"), picture: null, duration: null, as: "video", x: event.x, y: event.y });
      editor.carried = { title: "", picture: null, duration: null, as: "video", x: event.x, y: event.y };
      const at = ui.target();
      editor.carried = null;
      editor.addFiles(event.paths, at ? { at: at.at, track: at.track } : {});
    };
    const flush = () => void editor.flush();
    addEventListener("pagehide", flush);
    return () => {
      removeEventListener("pagehide", flush);
      app.commands = app.dropper = null;
      editor.close();
      closeFonts();
      Object.assign(ui, { exporting: false, camera: false, tempo: false, asked: null, job: null });
    };
  });

  // How the height is shared -------------------------------------------------------------------------------

  const LEAST = { below: 170, above: 250 };
  let below = $state(Number(localStorage.getItem("editor.height")) || 0);
  let total = $state(800);
  const lower = $derived(Math.max(LEAST.below, Math.min(total - LEAST.above, below || Math.min(total * 0.4, 540))));
  function resize(event: PointerEvent) {
    if (event.button !== 0) return;
    const node = event.currentTarget as HTMLElement;
    const [y, start] = [event.clientY, lower];
    const move = (event: PointerEvent) => (below = Math.max(LEAST.below, Math.min(total - LEAST.above, start + y - event.clientY)));
    node.setPointerCapture(event.pointerId);
    node.addEventListener("pointermove", move);
    node.addEventListener("lostpointercapture", () => {
      node.removeEventListener("pointermove", move);
      localStorage.setItem("editor.height", String(Math.round(below)));
    }, { once: true });
  }

  // Keys --------------------------------------------------------------------------------------------------

  /** Keys that a focused control needs for itself. */
  const OWN = /^(Space|Enter|Arrow\w+|Home|End|Page\w+)$/;
  const isBusy = () => !!document.querySelector("dialog[open]") || !!menus.open || app.finding || !!sheets.open;

  function onkeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || isTyping(event) || isBusy()) return;
    if (OWN.test(event.code) && (event.target as Element).matches?.("button:focus-visible, input:focus-visible, [role=dialog] *")) return;
    if (event.key === "Escape" && (event.target as Element).closest?.("[role=dialog]")) return;
    const id = commandFor(event);
    if (!id || id === "keys") return;
    // The browser tells about these in a way that has the clipboard with it.
    if (id === "paste") return;
    event.preventDefault();
    event.stopPropagation();
    if ((!event.repeat || repeats(id)) && canRun(id)) run(id);
  }

  function onpaste(event: ClipboardEvent) {
    if (isTyping(event) || isBusy()) return;
    const text = event.clipboardData?.getData("text/plain").trim() ?? "";
    if (isLink(text)) {
      editor.show("online");
      finder.query = text;
      finder.search();
    } else if (editor.holds) editor.paste();
  }

  $effect(() => {
    if (ui.asked !== "name" || !name) return;
    ui.asked = null;
    name.focus();
    name.select();
  });

  // Menus -------------------------------------------------------------------------------------------------

  function menu(at: number, clip: edit.AnyClip | null): MenuItem[] {
    if (!clip) return [
      item("paste", { run: () => void editor.paste(at) }),
      { ...item("marker"), run: () => editor.toggleMarker(at) },
      item("text"),
      item("add"),
      item("all", { divided: true }),
      item("fit"),
    ];
    const picture = edit.isPicture(clip);
    const media = editor.media.get(edit.sourceOf(clip) ?? "");
    return [
      item("split", { disabled: !edit.canSplit(clip, at), run: () => editor.split(at) }),
      item("copy", { divided: true }),
      item("cut"),
      item("duplicate"),
      ...(picture && media?.kind === "video" ? [item("freeze", { divided: true })] : []),
      ...(media ? [item("reverse")] : []),
      ...(editor.clips.size > 1 && !editor.isLinked ? [item("join")] : []),
      ...(editor.isLinked || editor.clips.size > 1 ? [{ ...item("link"), icon: editor.isLinked ? ("unlink" as const) : ("link" as const), label: editor.isLinked ? t("editor.detach") : t("editor.link") }] : []),
      ...(picture && media?.sounds.length && !editor.sounds.length ? [{ label: t("editor.restoreSound"), icon: "music" as const, run: () => editor.restoreSound() }] : []),
      item("delete", { danger: true, divided: true }),
      item("deleteGap", { label: editor.isMagnetic(editor.clips) ? t("editor.deleteKeep") : t("editor.deleteClose") }),
    ];
  }

  // The last video that was made --------------------------------------------------------------------------

  const job = $derived(ui.job ? app.jobs.find((one) => one.id === ui.job) : undefined);
  const making = $derived(job?.state === "running" || job?.state === "waiting");
  $effect(() => {
    if (job?.state === "done" && job.kind === "fit") forgetWhenDone(job.id);
  });

  const { carried } = $derived(editor);

  async function leave() {
    await editor.flush();
    app.project = null;
  }
</script>

<svelte:window onkeydowncapture={onkeydown} {onpaste} />

<div class="editor" bind:clientHeight={total}>
  <header>
    <button class="btn icon bare mirror" aria-label={t("projects.title")} {@attach tip(t("projects.title"))} onclick={leave}><Icon name="back" /></button>
    {#if editor.project}
      <input class="name" bind:this={name} value={editor.project.name} placeholder={t("projects.untitled")} aria-label={t("editor.renameProject")} maxlength="120" spellcheck="false" dir="auto" onchange={(event) => editor.patch({ name: event.currentTarget.value.trim() })} onkeydown={(event) => (event.key === "Enter" || event.key === "Escape") && event.currentTarget.blur()} />
    {/if}
    <span class="grow"></span>
    <button class={["btn main export", { making }]} data-tour="export" disabled={editor.empty} {@attach tip(t("editor.export"), keysOf("export"))} onclick={(event) => (event.currentTarget.blur(), run("export"))}>
      {#if making}<i style:transform="scaleX({1 - (job?.progress ?? 0)})"></i>{/if}
      <span><Icon name={job?.state === "done" ? "check" : "share"} size={17} />{making ? percent(job?.progress ?? 0) : job?.state === "done" ? (job.kind === "fit" ? t("job.copied") : t("editor.exported")) : t("editor.export")}</span>
    </button>
  </header>
  {#if editor.project}
    <div class="above">
      <Side />
      <Preview />
      <Details />
    </div>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="edge" onpointerdown={resize} ondblclick={() => ((below = 0), localStorage.removeItem("editor.height"))}></div>
    <div class="below" style:height="{lower}px">
      <Tools />
      <Timeline {menu} />
      {#if editor.empty && !editor.coming.length && !editor.carried}
        <div class="empty">
          <h2>{t("editor.emptyTitle")}</h2>
          <p class="dim">{t("editor.emptyText")}</p>
          <button class="btn" onclick={pick}><Icon name="import" size={17} />{t("editor.addFiles")}</button>
        </div>
      {/if}
    </div>
    <Lesson />
  {/if}
</div>

{#if carried}
  <div class={["ghost", { bare: !carried.picture }]} style:transform="translate({carried.x + 14}px, {carried.y + 12}px)">
    {#if carried.picture}<img src={carried.picture} alt="" />{/if}<span class="cut">{carried.title}</span>
  </div>
{/if}
{#if ui.exporting}<Export />{/if}
{#if ui.camera}<Camera />{/if}

<style>
  /* Texts and layers of effects, which nothing outside of the editor has. */
  :global(:root) {
    --title: #f4a261;
    --layer: #93a4c3;
  }
  :global(:root[data-theme="light"]) {
    --title: #b8590f;
    --layer: #54678c;
  }
  .editor {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--chrome);
    animation: appear var(--quick);
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 46px;
    padding: 0 12px 0 8px;
  }
  .name {
    field-sizing: content;
    min-width: 120px;
    max-width: 420px;
    height: 32px;
    padding: 0 9px;
    border: 0;
    border-radius: var(--r1);
    background: none;
    font-size: 16px;
    font-weight: 650;
    text-overflow: ellipsis;
  }
  .name:hover {
    background: var(--card);
  }
  .name:focus {
    background: var(--card);
    outline: 2px solid var(--accent-line);
    outline-offset: -2px;
    user-select: text;
  }
  .export {
    position: relative;
    min-width: 104px;
    overflow: hidden;
  }
  .export span {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .export i {
    position: absolute;
    inset: 0;
    background: rgb(0 0 0 / 0.28);
    transform-origin: right;
    transition: transform var(--slow) linear;
  }
  .above {
    flex: 1;
    display: grid;
    grid-template-columns: clamp(262px, 21vw, 400px) minmax(0, 1fr) clamp(284px, 20vw, 380px);
    min-height: 0;
  }
  .edge {
    position: relative;
    z-index: 2;
    flex: none;
    height: 9px;
    margin: -4px 0;
    cursor: ns-resize;
    touch-action: none;
  }
  .edge::after {
    content: "";
    position: absolute;
    inset: 4px 0;
    background: var(--line);
    transition: background var(--quick);
  }
  .edge:hover::after,
  .edge:active::after {
    background: var(--faint);
  }
  .below {
    position: relative;
    flex: none;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .empty {
    position: absolute;
    inset: 74px 0 0 132px;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 6px;
    text-align: center;
    pointer-events: none;
  }
  .empty .btn {
    margin-top: 8px;
    pointer-events: auto;
  }
  .ghost {
    position: fixed;
    top: 0;
    left: 0;
    z-index: 60;
    width: 132px;
    border-radius: var(--r1);
    background: var(--card);
    box-shadow: var(--shadow);
    font-size: 13px;
    font-weight: 600;
    overflow: hidden;
    pointer-events: none;
  }
  .ghost img {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    object-fit: cover;
  }
  .ghost span {
    display: block;
    padding: 6px 10px;
  }
  .ghost.bare {
    width: max-content;
    max-width: 220px;
  }
</style>
