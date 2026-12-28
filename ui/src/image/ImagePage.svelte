<script lang="ts">
  // The image editor: tools on the left, the picture in the middle, how things look on the right.
  import { onMount, untrack } from "svelte";
  import Icon from "../components/Icon.svelte";
  import Ticks from "../components/Ticks.svelte";
  import Tour from "../components/Tour.svelte";
  import { closeFonts, openFonts } from "../editor/fonts";
  import { isLink } from "../lib/finder.svelte";
  import { number, t } from "../lib/i18n.svelte";
  import { isTyping } from "../lib/keys";
  import { menu as menus, openMenu } from "../lib/menu.svelte";
  import { nav } from "../lib/nav.svelte";
  import { sheets } from "../lib/sheets.svelte";
  import { app } from "../lib/state.svelte";
  import { tip } from "../lib/tip.svelte";
  import { closeLab } from "./adjust";
  import { canRun, commandFor, commandOf, dragOut, item, keysOf, listed, repeats, run, type CommandId } from "./commands";
  import ExportSheet from "./ExportSheet.svelte";
  import Leave from "./Leave.svelte";
  import Layers from "./look/Layers.svelte";
  import Look from "./look/Look.svelte";
  import { USUAL } from "./look/Swatches.svelte";
  import { placeUnder } from "./panel/carry";
  import Side from "./panel/Side.svelte";
  import SizeSheet from "./SizeSheet.svelte";
  import Stage from "./Stage.svelte";
  import Start from "./Start.svelte";
  import { studio } from "./studio.svelte";
  import ToolStrip from "./ToolStrip.svelte";

  let name = $state<HTMLInputElement | null>(null);
  /** Where to go once it is decided what happens to the changes. */
  let leaving = $state.raw<{ then: () => void } | null>(null);
  let width = $state(innerWidth);
  let peek = $state(true);
  const narrow = $derived(width < 1080);
  /** With little room it is either the pictures to add or the look, so that the picture keeps its place. */
  const looking = $derived(!narrow || (peek && !studio.panel));

  // The page follows the address, and asks before it throws anything away.
  const wanted = $derived(nav.now.page === "image" ? nav.now.clip : undefined);
  /** A new picture may be asked for before the library has heard of it. */
  const known = $derived(!!wanted && app.clipById.has(wanted));
  $effect(() => {
    if (known && wanted) untrack(() => follow(wanted));
  });
  function follow(id: string) {
    const clip = app.clipById.get(id);
    if (!clip || studio.clip === id) return;
    ask(() => void studio.openClip(clip));
  }
  function ask(then: () => void) {
    if (studio.sheet && studio.isChanged && (studio.canUndo || !studio.clip)) leaving = { then };
    else then();
  }
  // Going back from a picture to the start page puts the picture away.
  let before: string | undefined;
  $effect(() => {
    const [id, here] = [wanted, nav.now.page === "image"];
    untrack(() => {
      const gone = before;
      before = id;
      if (here && !id && gone && gone === studio.clip) ask(() => studio.close());
    });
  });
  // And the address follows the picture, which has another one after it was saved as a new one.
  $effect(() => {
    const id = studio.clip ?? undefined;
    if (!studio.sheet) return;
    untrack(() => !leaving && nav.now.page === "image" && nav.now.clip !== id && nav.replace({ page: "image", clip: id }));
  });

  onMount(() => {
    openFonts();
    app.commands = listed;
    app.dropper = (event) => {
      if (event.type === "leave") return void (studio.carried = null);
      if (event.type === "over") return void (studio.carried = { picture: "", title: t("image.pictures"), x: event.x, y: event.y });
      studio.carried = null;
      const at = placeUnder(event.x, event.y) ?? undefined;
      for (const path of event.paths) void studio.addFrom({ type: "file", path }, { name: path.split(/[\\/]/).at(-1)! }, at);
    };
    // The window may be closed at any time, and is gone completely then.
    const keep = () => void studio.keep();
    addEventListener("pagehide", keep);
    return () => {
      removeEventListener("pagehide", keep);
      keep();
      app.commands = app.dropper = null;
      studio.typing = null;
      studio.sizing = null;
      studio.exporting = false;
      studio.compositor.forget();
      studio.compositor.rest();
      studio.pictures.rest();
      closeFonts();
      closeLab();
    };
  });
  $effect(() => {
    if (studio.sheet) app.commands = listed;
  });

  const OWN = /^(Space|Enter|Arrow\w+|Home|End|Page\w+)$/;
  const isBusy = () => !!document.querySelector("dialog[open]") || !!menus.open || app.finding || !!sheets.open;
  const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };

  function onkeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || isTyping(event) || isBusy()) return;
    if (OWN.test(event.code) && (event.target as Element).matches?.("button:focus-visible, input:focus-visible, [role=dialog] *")) return;
    const stop = () => (event.preventDefault(), event.stopPropagation());
    if (!studio.sheet) return;
    const plain = !event.ctrlKey && !event.metaKey && !event.altKey;
    if (plain && ARROWS[event.key]) {
      stop();
      const by = event.shiftKey ? 10 : 1;
      const [x, y] = ARROWS[event.key];
      if (studio.picked.length) studio.nudge(x * by, y * by);
      else studio.pan(-x * 60, -y * 60);
      return;
    }
    if (event.key === "Enter" && studio.crop) return stop(), studio.applyCrop();
    if (event.key === "Enter" && studio.only && (studio.only.kind === "text" || studio.only.kind === "bubble")) return stop(), void (studio.typing = studio.only.id);
    if (plain && !event.shiftKey && /^Digit[1-9]$/.test(event.code)) return stop(), studio.paint(USUAL[Number(event.code.slice(5)) - 1]);
    const id = commandFor(event);
    if (!id || id === "keys") return;
    // The browser tells about this one in a way that has the clipboard with it.
    if (id === "paste") return;
    stop();
    if ((!event.repeat || repeats(id)) && canRun(id)) run(id);
  }
  function onpaste(event: ClipboardEvent) {
    if (isTyping(event) || isBusy()) return;
    const text = event.clipboardData?.getData("text/plain").trim() ?? "";
    const hasPicture = [...(event.clipboardData?.files ?? [])].some((file) => file.type.startsWith("image/"));
    if (!hasPicture && isLink(text)) return void studio.addFrom({ type: "url", url: text });
    if (studio.sheet || hasPicture) void studio.paste(event);
    else void studio.openClipboard();
  }
  function ondrop(event: DragEvent) {
    event.preventDefault();
    const at = placeUnder(event.clientX, event.clientY) ?? undefined;
    for (const file of event.dataTransfer?.files ?? []) if (file.type.startsWith("image/")) void studio.addBlob(file, { name: file.name }, at);
  }

  $effect(() => {
    if (studio.asked !== "name" || !name) return;
    studio.asked = null;
    name.select();
  });

  function close() {
    ask(() => {
      studio.close();
      if (nav.now.page === "image" && nav.now.clip) nav.canBack ? nav.back() : nav.replace({ page: "image" });
    });
  }
  const zoomed = $derived(number(studio.view.zoom * 100, studio.view.zoom < 0.1 ? 1 : 0));
</script>

<svelte:window onkeydowncapture={onkeydown} {onpaste} onresize={() => (width = innerWidth)} ondragover={(event) => event.preventDefault()} {ondrop} />

{#snippet tool(id: CommandId, on?: boolean)}
  {const { icon, label } = $derived(commandOf(id))}
  <button class={["btn icon bare", { on }]} aria-label={t(label)} aria-pressed={on} disabled={!canRun(id)} {@attach tip(t(label), keysOf(id))} onclick={(event) => (event.currentTarget.blur(), run(id))}><Icon name={icon!} size={17} /></button>
{/snippet}

{#if studio.sheet || studio.loading}
  <div class="page">
    <header>
      <button class="btn icon bare" aria-label={t("action.close")} {@attach tip(t("action.close"))} onclick={close}><span class="mirror"><Icon name="back" /></span></button>
      <input class="name" bind:this={name} bind:value={studio.title} placeholder={t("image.untitled")} aria-label={t("clip.title")} maxlength="120" spellcheck="false" dir="auto" onkeydown={(event) => (event.key === "Enter" || event.key === "Escape") && (event.stopPropagation(), event.currentTarget.blur())} />
      <span class="group" data-tour="history">{@render tool("undo")}{@render tool("redo")}</span>
      <span class="grow"></span>
      <span class="group wide">
        {@render tool("zoomOut")}
        <button class="zoom num" aria-label={t("image.zoom")} onclick={(event) => openMenu(event, () => [item("fit"), item("actual"), item("zoomIn"), item("zoomOut"), { ...item("snapping", { divided: true }), checked: studio.options.snapping }], { end: true })}>{zoomed}%</button>
        {@render tool("zoomIn")}
      </span>
      <button class={["btn bare", { on: studio.panel }]} data-tour="add" aria-pressed={!!studio.panel} {@attach tip(t("image.addHint"), keysOf("library"))} onclick={(event) => (event.currentTarget.blur(), studio.show(studio.panel ? null : "library"))}><Icon name="image" size={17} /><span class="word">{t("image.addPicture")}</span></button>
      <button class="btn icon bare" aria-label={t("action.more")} aria-haspopup="menu" onclick={(event) => openMenu(event, () => [item("saveNew"), item("export"), item("add"), item("paste"), item("resize", { divided: true }), item("canvas"), item("turnRight"), item("flipX"), { ...item("follow", { divided: true }), icon: undefined, checked: studio.options.follow, stay: true }, item("keys", { divided: true })], { end: true })}><Icon name="more" /></button>
      <button class="btn icon bare" aria-label={t("image.dragOut")} {@attach tip(t("image.dragOut"))} onpointerdown={(event) => event.button === 0 && void dragOut()}><Icon name="drag" size={17} /></button>
      <button class="btn" disabled={!!studio.busy || (!studio.isChanged && !!studio.clip)} {@attach tip(t("action.save"), keysOf("save"))} onclick={() => run("save")}><Icon name={studio.done === "save" ? "check" : "save"} size={17} /><span class="word">{t(studio.done === "save" ? "image.saved" : "action.save")}</span></button>
      <button class={["btn main copy", { done: studio.done === "copy" }]} data-tour="copyImage" disabled={studio.busy === "copy"} {@attach tip(t("image.copyAll"), keysOf("copy"))} onclick={() => void studio.copyAll()}><Icon name={studio.done === "copy" ? "copied" : "copy"} size={17} />{t(studio.done === "copy" ? "job.copied" : "action.copy")}</button>
      {#if narrow}<button class={["btn icon bare", { on: looking }]} aria-label={t("player.details")} aria-pressed={looking} onclick={() => ((peek = !looking), studio.show(null))}><Icon name="settings" size={17} /></button>{/if}
    </header>
    <div class="body">
      {#if studio.sheet}
        <ToolStrip />
        {#if studio.panel}<Side />{/if}
        <Stage />
        {#if looking}
          <aside aria-label={t("player.details")} data-tour="look">
            <div class="tabs" role="tablist">
              <button role="tab" aria-selected={studio.tab === "look"} onclick={() => (studio.tab = "look")}>{t("image.tab.look")}</button>
              <button role="tab" aria-selected={studio.tab === "layers"} onclick={() => (studio.tab = "layers")}>{t("image.layers")}<span class="count num">{studio.items.length}</span></button>
            </div>
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class={["scroll", { list: studio.tab === "layers" }]} onpointerdown={(event) => (event.target as Element).closest("input[type=range]") && addEventListener("pointerup", () => setTimeout(() => studio.settle()), { once: true })}>
              {#if studio.tab === "layers"}<Layers />{:else}<Look />{/if}
            </div>
          </aside>
        {/if}
      {:else}
        <div class="wait">{#if studio.preview}<img src={studio.preview} alt="" />{/if}<div class="ticks"><Ticks value={null} height={8} label={t("image.loading")} /></div></div>
      {/if}
      {#if studio.loading && studio.sheet}<div class="loading" role="status"><Ticks value={null} height={8} tone="text" />{t("image.loading")}</div>{/if}
    </div>
  </div>
  {#if studio.sheet}
    <Tour name="image" steps={[{ at: "tools", text: "image.tour.tools" }, { at: "look", text: "image.tour.look" }, { at: "add", text: "image.tour.add" }, { at: "copyImage", text: "image.tour.copy" }]} />
  {/if}
{:else}
  <Start />
{/if}

{#if studio.carried}
  <div class="ghost" style:transform="translate({studio.carried.x + 14}px, {studio.carried.y + 12}px)">
    {#if studio.carried.picture}<img src={studio.carried.picture} alt="" referrerpolicy="no-referrer" />{/if}<span class={["cut", { sign: !studio.carried.picture && studio.carried.title.length < 6 }]}>{studio.carried.title}</span>
  </div>
{/if}
{#if studio.sizing && studio.sheet}<SizeSheet />{/if}
{#if studio.exporting && studio.sheet}<ExportSheet />{/if}
{#if leaving}<Leave then={leaving.then} onclose={(left) => {
  leaving = null;
  // Stayed: the address has to say again which picture is open.
  if (!left && nav.now.page === "image" && wanted !== (studio.clip ?? undefined)) nav.replace({ page: "image", clip: studio.clip ?? undefined });
}} />{/if}

<style>
  .page {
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
    flex: 0 1 auto;
    min-width: 90px;
    max-width: 320px;
    height: 32px;
    padding: 0 9px;
    border: 0;
    border-radius: var(--r1);
    background: none;
    font-size: 16px;
    font-weight: 650;
    text-overflow: ellipsis;
  }
  .name::placeholder {
    color: var(--dim);
    opacity: 1;
  }
  .name:hover {
    background: var(--card);
  }
  .name:focus {
    background: var(--card);
    outline: 2px solid var(--accent-line);
    outline-offset: -2px;
    user-select: text;
    -webkit-user-select: text;
  }
  .group {
    display: flex;
    align-items: center;
  }
  .on {
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .zoom {
    min-width: 54px;
    height: var(--control);
    border-radius: var(--r1);
    color: var(--dim);
    font-size: 13px;
    font-weight: 600;
    text-align: center;
  }
  .zoom:hover {
    color: var(--text);
    background: var(--raised);
  }
  .copy {
    min-width: 104px;
  }
  .body {
    position: relative;
    flex: 1;
    display: flex;
    min-height: 0;
  }
  aside {
    flex: none;
    display: flex;
    flex-direction: column;
    width: clamp(272px, 20vw, 340px);
    min-height: 0;
    background: var(--chrome);
  }
  .tabs {
    flex: none;
    display: flex;
    gap: 2px;
    height: 44px;
    padding: 4px 10px 0;
    border-bottom: 1px solid var(--line);
  }
  .tabs button {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 100%;
    padding: 0 8px;
    color: var(--faint);
    font-size: 14.5px;
    font-weight: 620;
  }
  .tabs button:hover {
    color: var(--text);
  }
  .tabs button[aria-selected="true"] {
    color: var(--text);
    box-shadow: inset 0 -2px 0 var(--accent-line);
  }
  .count {
    color: var(--faint);
    font-size: 12.5px;
    font-weight: 560;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    padding: 0 8px 12px 18px;
    overflow-y: scroll;
  }
  .scroll.list {
    padding: 8px 0 0 10px;
    overflow: hidden;
  }
  .wait {
    flex: 1;
    display: grid;
    place-items: center;
    background: var(--stage);
  }
  .wait > * {
    grid-area: 1 / 1;
  }
  .wait img {
    width: min(80%, 1100px);
    max-height: 80%;
    object-fit: contain;
    filter: blur(1px);
  }
  .ticks {
    align-self: end;
    width: 160px;
    margin-bottom: 26px;
  }
  .loading {
    position: absolute;
    inset-inline-start: 50%;
    bottom: 18px;
    display: grid;
    gap: 7px;
    width: 190px;
    margin-inline-start: -95px;
    padding: 10px 14px;
    border-radius: var(--r2);
    background: var(--card);
    box-shadow: var(--shadow);
    font-size: 13px;
    text-align: center;
  }
  .ghost {
    position: fixed;
    top: 0;
    left: 0;
    z-index: 60;
    max-width: 150px;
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
    width: 150px;
    max-height: 120px;
    object-fit: cover;
  }
  .ghost span {
    display: block;
    padding: 6px 10px;
  }
  .ghost .sign {
    font-size: 30px;
    line-height: 1;
  }
  @media (max-width: 1080px) {
    .wide {
      display: none;
    }
  }
  @media (max-width: 860px) {
    .word {
      display: none;
    }
    .name {
      max-width: 140px;
    }
  }
</style>
