<script lang="ts">
  // The clips by day. Only the rows in view exist, so ten thousand clips scroll like fifty.
  import { onMount, tick } from "svelte";
  import Empty from "../components/Empty.svelte";
  import GameIcon from "../components/GameIcon.svelte";
  import Icon from "../components/Icon.svelte";
  import Keys from "../components/Keys.svelte";
  import { copyFiles, copyManyToFit, importFiles, openClip, editPicture, openInEditor, setFavorite, trash, deleteForever } from "../lib/actions";
  import { KINDS, type Sign } from "../lib/colours";
  import { startDrag } from "../lib/drag.svelte";
  import { day } from "../lib/format";
  import { t, tn } from "../lib/i18n.svelte";
  import { commandKey, isTyping } from "../lib/keys";
  import { library, NO_FILTER } from "../lib/library.svelte";
  import { openContextMenu } from "../lib/menu.svelte";
  import { dayAt, layout, visible, walk, within, type Step } from "../lib/rows";
  import { nav } from "../lib/nav.svelte";
  import { app } from "../lib/state.svelte";
  import { tintOf } from "../lib/tint.svelte";
  import Card from "./Card.svelte";
  import { clipMenu, rename } from "./menus";

  const PAD = 18;
  /** Title and facts below the picture. */
  const WORDS = 74;
  /** Rows that are ready before they scroll into view. */
  const AHEAD = 320;

  const SHELF: Record<string, Sign> = { favorites: { icon: "star", colour: "--star" }, recordings: KINDS.recording, screenshots: KINDS.screenshot, exports: KINDS.export };

  let scroller = $state<HTMLElement | null>(null);
  let width = $state(0);
  let view = $state(0);
  let top = $state(library.scroll);

  const gap = $derived(app.settings.compact ? 12 : 16);
  const inner = $derived(Math.max(0, width - PAD * 2));
  const columns = $derived(Math.max(1, Math.floor((inner + gap) / (Math.min(library.size, inner) + gap))));
  const cell = $derived((inner - gap * (columns - 1)) / columns);
  const shape = $derived({ columns, card: Math.round((cell * 9) / 16) + WORDS, day: 40, gap, between: 16 });
  const plan = $derived(layout(library.shown, shape, library.byDay));
  const rows = $derived(width ? visible(plan.rows, top - AHEAD, top + view + AHEAD) : []);
  /** The day that the topmost row belongs to stays in sight. */
  const current = $derived(library.byDay && top > 8 ? dayAt(plan.rows, top + 2) : null);

  onMount(() => {
    if (scroller) scroller.scrollTop = library.scroll;
    return () => (library.scroll = top);
  });

  const played = (row: { clips: { game: string | null }[] }) => [...new Set(row.clips.map((clip) => clip.game))].slice(0, 3);

  // Keyboard -------------------------------------------------------------------------------------------

  const STEPS: Record<string, Step> = { ArrowUp: "up", ArrowDown: "down", Home: "home", End: "end", PageUp: "pageUp", PageDown: "pageDown" };

  async function focusClip(at: number) {
    const clip = library.shown[at];
    const row = plan.rows[plan.rowOf[at]];
    if (!clip || !row || !scroller) return;
    library.focus = clip.id;
    const from = row.top - (at < columns ? 80 : 46);
    const to = row.top + row.height + 20 - view;
    if (scroller.scrollTop > from) scroller.scrollTop = from;
    else if (scroller.scrollTop < to) scroller.scrollTop = to;
    top = scroller.scrollTop;
    await tick();
    scroller.querySelector<HTMLElement>(`[data-clip="${CSS.escape(clip.id)}"]`)?.focus({ preventScroll: true });
  }

  function onkeydown(event: KeyboardEvent) {
    if (isTyping(event) || event.defaultPrevented || nav.now.clip || document.querySelector("dialog[open]")) return;
    const command = commandKey(event);
    const at = library.focus ? (library.indexOf.get(library.focus) ?? -1) : -1;
    const clip = library.shown[at];
    const ids = library.chosen.size ? [...library.chosen] : clip ? [clip.id] : [];
    const onButton = event.target instanceof HTMLButtonElement;
    const rtl = document.documentElement.dir === "rtl";
    const step = event.key === "ArrowLeft" ? (rtl ? "right" : "left") : event.key === "ArrowRight" ? (rtl ? "left" : "right") : STEPS[event.key];

    if (event.altKey) return;
    if (command && event.code === "KeyA") library.all();
    else if (command && event.code === "KeyC" && ids.length) event.shiftKey ? copyFiles(ids, true) : copyManyToFit(ids);
    else if (command) return;
    else if (step && library.shown.length) {
      const next = at < 0 ? 0 : walk(plan, at, step, Math.max(1, Math.floor(view / (shape.card + gap))));
      const id = library.shown[next].id;
      if (event.shiftKey) {
        library.anchor ??= clip?.id ?? id;
        library.reach(id);
      }
      focusClip(next);
    } else if (event.key === "Escape" && library.chosen.size) library.clear();
    else if (event.key === "Enter" && clip && !onButton) openClip(clip.id);
    else if (event.key === " " && clip && !onButton) library.toggle(clip.id);
    else if ((event.key === "Delete" || event.key === "Backspace") && ids.length) library.shelf === "trash" ? deleteForever(ids) : trash(ids);
    else if (event.key === "F2" && clip) rename(clip);
    else if (event.code === "KeyF" && ids.length) setFavorite(ids, !ids.every((id) => app.clipById.get(id)?.favorite));
    else if (event.code === "KeyC" && ids.length) copyManyToFit(ids);
    else if (event.code === "KeyE" && clip) clip.kind === "screenshot" ? editPicture(clip.id) : openInEditor(clip);
    else return;
    event.preventDefault();
  }

  // Pointer --------------------------------------------------------------------------------------------

  function choose(event: MouseEvent, id: string) {
    library.focus = id;
    if (event.shiftKey) library.reach(id, commandKey(event));
    else if (commandKey(event) || library.chosen.size) library.toggle(id);
    else openClip(id);
  }

  let box = $state<{ left: number; top: number; width: number; height: number } | null>(null);

  /** A rectangle over empty space chooses what it touches. */
  function marquee(event: PointerEvent) {
    if (event.button !== 0 || !scroller || (event.target as HTMLElement).closest("[data-clip], button")) return;
    // On the scrollbar.
    if (event.clientX > scroller.getBoundingClientRect().left + scroller.clientWidth) return;
    const keep = event.shiftKey || commandKey(event) ? new Set(library.chosen) : new Set<string>();
    const area = scroller;
    const at = (x: number, y: number) => {
      const frame = area.getBoundingClientRect();
      return [x - frame.left, y - frame.top + area.scrollTop];
    };
    const [x0, y0] = at(event.clientX, event.clientY);
    let [px, py] = [event.clientX, event.clientY];
    let frame = 0;

    const draw = () => {
      const bounds = area.getBoundingClientRect();
      // Near an edge the list moves along.
      const over = py < bounds.top + 30 ? py - bounds.top - 30 : py > bounds.bottom - 30 ? py - bounds.bottom + 30 : 0;
      if (box && over) area.scrollTop += over * 0.4;
      const [x, y] = at(px, py);
      if (!box && Math.hypot(x - x0, y - y0) < 5) return void (frame = requestAnimationFrame(draw));
      box = { left: Math.min(x, x0), top: Math.min(y, y0), width: Math.abs(x - x0), height: Math.abs(y - y0) };
      const hits = within(plan.rows, shape, inner, { left: box.left - PAD, right: box.left + box.width - PAD, top: box.top, bottom: box.top + box.height });
      const next = new Set([...keep, ...hits.map((one) => library.shown[one].id)]);
      if (next.size !== library.chosen.size || [...next].some((id) => !library.chosen.has(id))) library.chosen = next;
      frame = requestAnimationFrame(draw);
    };
    const move = (event: PointerEvent) => ([px, py] = [event.clientX, event.clientY]);
    const stop = () => {
      cancelAnimationFrame(frame);
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", stop);
      if (!box && !keep.size) library.clear();
      box = null;
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", stop);
    frame = requestAnimationFrame(draw);
  }

  const byHand = $derived(app.settings.mode === "manual");
  const hotkey = $derived(app.settings.hotkeys.find((key) => key.action === (byHand ? "toggleRecording" : "clip"))?.keys ?? "");
</script>

<svelte:window {onkeydown} />

<div class="frame">
  {#if current}
    <div class="current" aria-hidden="true" style:padding-inline="{PAD}px"><h2>{day(current.at)}</h2></div>
  {/if}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="scroller" bind:this={scroller} bind:clientWidth={width} bind:clientHeight={view} onscroll={(event) => (top = event.currentTarget.scrollTop)} onpointerdown={marquee}>
    {#if library.shown.length}
      <div class="sizer" role="grid" aria-label={t("page.library")} aria-multiselectable="true" aria-rowcount={plan.rows.length} style:height="{plan.height + 28}px" style:margin="0 {PAD}px">
        {#each rows as row (row.key)}
          {#if row.type === "day"}
            <div class="day" role="row" style:transform="translateY({row.top}px)" style:height="{row.height}px">
              <div role="gridcell"><h2>{day(row.at)}</h2></div>
              {#each played(row) as id (id)}<span class="game" style={tintOf(id)}><GameIcon {id} size={15} /><span class="cut">{(id && app.gameById.get(id)?.name) || t("clip.screen")}</span></span>{/each}
              <span class="faint num minor">{tn("library.count", row.clips.length)}</span>
            </div>
          {:else}
            <div class="cards" role="row" style:transform="translateY({row.top}px)" style:height="{row.height}px" style:gap="{gap}px" style:grid-template-columns="repeat({columns}, minmax(0, 1fr))">
              {#each row.clips as clip, at (clip.id)}
                <Card
                  {clip}
                  height={shape.card - WORDS}
                  wide={cell > 230}
                  roomy={cell > 310}
                  chosen={library.chosen.has(clip.id)}
                  choosing={library.chosen.size > 0}
                  tabbable={library.focus ? library.focus === clip.id : row.first + at === 0}
                  first={row.first + at === 0}
                  onfocus={() => (library.focus = clip.id)}
                  onclick={(event) => choose(event, clip.id)}
                  ontoggle={() => library.toggle(clip.id)}
                  onpointerdown={(event) => startDrag(event, () => library.about(clip.id))}
                  oncontextmenu={(event) => openContextMenu(event, () => clipMenu(library.about(clip.id)))}
                />
              {/each}
            </div>
          {/if}
        {/each}
      </div>
    {:else if library.filtered}
      <Empty icon="search" title={t("library.nothing")} text={t("library.nothingText")}>
        <button class="btn" onclick={() => (library.filter = NO_FILTER)}>{t("filter.clear")}</button>
      </Empty>
    {:else if library.shelf === "trash"}
      <Empty icon="trash" colour="--dim" title={t("library.trashEmpty")} text={t("library.trashText")} />
    {:else if library.shelf === "all"}
      <Empty icon="clip" title={t("library.empty")} text={t(byHand ? "mode.handText" : "library.emptyText")}>
        {#if hotkey}<div class="press"><Keys keys={hotkey} /></div>{/if}
        <button class="btn" onclick={() => importFiles()}><Icon name="import" />{t("library.import")}</button>
      </Empty>
    {:else}
      <Empty {...SHELF[library.shelf] ?? { icon: "album" }} title={t("library.shelfEmpty")} text={library.shelf.startsWith("album:") ? t("library.albumText") : undefined} />
    {/if}
    {#if box}<div class="marquee" style:left="{box.left}px" style:top="{box.top}px" style:width="{box.width}px" style:height="{box.height}px"></div>{/if}
  </div>
</div>

<style>
  .frame {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .scroller {
    position: relative;
    height: 100%;
    overflow-y: auto;
    scrollbar-gutter: stable;
    contain: strict;
  }
  .sizer {
    position: relative;
  }
  .day,
  .cards {
    position: absolute;
    inset-inline: 0;
    top: 0;
  }
  .cards {
    display: grid;
  }
  .day {
    display: flex;
    align-items: center;
    gap: 14px;
    padding-bottom: 6px;
    white-space: nowrap;
  }
  .game {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--tint-ink, var(--dim));
    font-weight: 530;
  }
  .current {
    position: absolute;
    inset: 0 12px auto 0;
    z-index: 5;
    display: flex;
    align-items: center;
    height: 40px;
    background: var(--stage);
    box-shadow: 0 1px 0 var(--line);
    animation: appear var(--quick);
  }
  /* The one key that matters here, on a line of its own. */
  .press {
    width: 100%;
    margin: 6px 0 14px;
  }
  .press :global(.keys) {
    transform: scale(1.7);
  }
  .marquee {
    position: absolute;
    z-index: 6;
    border: 1px solid var(--accent-line);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    pointer-events: none;
  }
</style>
