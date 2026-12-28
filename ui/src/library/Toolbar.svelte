<script lang="ts">
  import Icon, { type IconName } from "../components/Icon.svelte";
  import Slider from "../components/Slider.svelte";
  import type { ClipKind } from "../lib/api";
  import { copyManyToFit, deleteForever, emptyTrash, restore, setFavorite, trash } from "../lib/actions";
  import { address } from "../lib/bridge";
  import { KINDS } from "../lib/colours";
  import { megabytes } from "../lib/format";
  import { number, t, tn, type Key } from "../lib/i18n.svelte";
  import { commandKey, isTyping } from "../lib/keys";
  import { library, NO_FILTER, type DateRange, type LengthRange, type Sort } from "../lib/library.svelte";
  import { openMenu, type MenuItem } from "../lib/menu.svelte";
  import { app } from "../lib/state.svelte";
  import { tip } from "../lib/tip.svelte";
  import { albumItems } from "./menus";

  let { side, ontoggle }: { side: boolean; ontoggle: () => void } = $props();

  const ORDER: ClipKind[] = ["replay", "recording", "screenshot", "export", "imported"];
  const LENGTHS: LengthRange[] = ["short", "medium", "long"];
  const DATES: DateRange[] = ["today", "week", "month", "year"];
  const SORTS: Sort[] = ["newest", "oldest", "longest", "largest", "title"];

  const filter = $derived(library.filter);
  const flip = <T,>(list: T[], one: T) => (list.includes(one) ? list.filter((other) => other !== one) : [...list, one]);

  const gameItems = (): MenuItem[] =>
    app.games
      .filter((game) => game.clips)
      .map((game) => ({
        label: game.name,
        image: game.icon ? address(`icon/${game.id}`) : undefined,
        icon: "games",
        note: number(game.clips),
        checked: library.filter.games.includes(game.id),
        stay: true,
        run: () => library.narrow({ games: flip(library.filter.games, game.id) }),
      }));
  const kindItems = (): MenuItem[] =>
    ORDER.map((kind) => ({ label: t(`kind.${kind}`), ...KINDS[kind], checked: library.filter.kinds.includes(kind), stay: true, run: () => library.narrow({ kinds: flip(library.filter.kinds, kind) }) }));
  const albumFilter = (): MenuItem[] =>
    app.albums.map((album) => ({ label: album.name, icon: "album", checked: library.filter.albums.includes(album.id), stay: true, run: () => library.narrow({ albums: flip(library.filter.albums, album.id) }) }));
  const lengthItems = (): MenuItem[] =>
    LENGTHS.map((length) => ({ label: t(`length.${length}`), checked: library.filter.length === length, run: () => library.narrow({ length: library.filter.length === length ? null : length }) }));
  const dateItems = (): MenuItem[] =>
    DATES.map((date) => ({ label: t(`date.${date}`), checked: library.filter.date === date, run: () => library.narrow({ date: library.filter.date === date ? null : date }) }));

  const names = (ids: string[], name: (id: string) => string) => (ids.length === 1 ? name(ids[0]) : String(ids.length));

  /** What each one is set to, or `null`. */
  const filters = $derived<{ name: Key; icon: IconName; items: () => MenuItem[]; value: string | null; clear: () => void }[]>([
    { name: "filter.game", icon: "games", items: gameItems, value: filter.games.length ? names(filter.games, (id) => app.gameById.get(id)?.name ?? "") : null, clear: () => library.narrow({ games: [] }) },
    { name: "filter.kind", icon: "clip", items: kindItems, value: filter.kinds.length ? names(filter.kinds, (kind) => t(`kind.${kind as ClipKind}`)) : null, clear: () => library.narrow({ kinds: [] }) },
    ...(app.albums.length ? [{ name: "filter.album" as const, icon: "album" as const, items: albumFilter, value: filter.albums.length ? names(filter.albums, (id) => app.albums.find((album) => album.id === id)?.name ?? "") : null, clear: () => library.narrow({ albums: [] }) }] : []),
    { name: "filter.length", icon: "clock", items: lengthItems, value: filter.length && t(`length.${filter.length}`), clear: () => library.narrow({ length: null }) },
    { name: "filter.date", icon: "calendar", items: dateItems, value: filter.date && t(`date.${filter.date}`), clear: () => library.narrow({ date: null }) },
  ]);

  const everything = (): MenuItem[] => [
    ...filters.map(({ name, icon, items, value }) => ({ label: t(name), icon, note: value ?? undefined, items })),
    { label: t("filter.favorites"), icon: "star", colour: "--star", checked: library.filter.favorites, stay: true, run: () => library.narrow({ favorites: !library.filter.favorites }) },
    { label: t("filter.clear"), icon: "clear", divided: true, disabled: !library.filtered, run: () => (library.filter = NO_FILTER) },
  ];

  const sortItems = (): MenuItem[] => SORTS.map((sort) => ({ label: t(`sort.by.${sort}`), checked: library.sort === sort, run: () => (library.sort = sort) }));

  const chosen = $derived([...library.chosen]);
  const inTrash = $derived(library.shelf === "trash");
  const allFavorites = $derived(chosen.every((id) => app.clipById.get(id)?.favorite));

  let search = $state<HTMLInputElement | null>(null);
  function onkeydown(event: KeyboardEvent) {
    if ((commandKey(event) && event.code === "KeyF") || (event.key === "/" && !isTyping(event))) {
      event.preventDefault();
      search?.focus();
      search?.select();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="bar" role="toolbar" aria-label={chosen.length ? t("select.title") : t("filter.title")}>
  <button class="btn icon bare" aria-label={side ? t("shell.hideSide") : t("shell.showSide")} {@attach tip(side ? t("shell.hideSide") : t("shell.showSide"))} onclick={ontoggle}><span class="mirror"><Icon name="side" /></span></button>

  {#if chosen.length}
    <button class="btn icon bare" aria-label={t("select.clear")} {@attach tip(t("select.clear"), "Escape")} onclick={() => library.clear()}><Icon name="close" /></button>
    <strong class="num count">{tn("select.count", chosen.length)}</strong>
    <div class="grow"></div>
    {#if inTrash}
      <button class="btn" onclick={() => restore(chosen)}><Icon name="reset" /><span class="name">{t("clip.restore")}</span></button>
      <button class="btn danger" onclick={() => deleteForever(chosen)}><Icon name="trash" /><span class="name">{t("clip.deleteForever")}</span></button>
    {:else}
      <button class="btn main" aria-label={t("clip.copyFit", { size: megabytes(app.settings.export.targetMb) })} {@attach tip(t("clip.copyFit", { size: megabytes(app.settings.export.targetMb) }))} onclick={() => copyManyToFit(chosen)}><Icon name="copy" /><span class="name">{t("action.copy")}</span></button>
      <button class="btn" aria-label={t("album.addTo")} onclick={(event) => openMenu(event, () => albumItems(chosen), { end: true })}><Icon name="albumAdd" /><span class="name">{t("album.addTo")}</span></button>
      <button class="btn icon" aria-label={t("clip.favorite")} aria-pressed={allFavorites} {@attach tip(t("clip.favorite"), "KeyF")} onclick={() => setFavorite(chosen, !allFavorites)}><Icon name={allFavorites ? "starFull" : "star"} /></button>
      <button class="btn icon" aria-label={t("clip.trash")} {@attach tip(t("clip.trash"), "Delete")} onclick={() => trash(chosen)}><Icon name="trash" /></button>
    {/if}
  {:else if app.clips.length}
    <div class="filters" data-tour="filters">
      {#each filters as { name, icon, items, value, clear } (name)}
        <div class={["filter", { on: value }]}>
          <button aria-label={value ? `${t(name)}: ${value}` : t(name)} aria-haspopup="menu" {@attach value ? tip(t(name)) : undefined} onclick={(event) => openMenu(event, items)}>
            <Icon name={icon} size={17} /><span class="cut">{value ?? t(name)}</span>{#if !value}<Icon name="chevron" size={14} />{/if}
          </button>
          {#if value}<button class="off" aria-label={t("filter.remove", { name: t(name) })} onclick={clear}><Icon name="close" size={13} /></button>{/if}
        </div>
      {/each}
      <button class={["btn icon bare", { starred: filter.favorites }]} aria-pressed={filter.favorites} aria-label={t("filter.favorites")} {@attach tip(t("filter.favorites"))} onclick={() => library.narrow({ favorites: !filter.favorites })}><Icon name={filter.favorites ? "starFull" : "star"} /></button>
    </div>
    <button class={["btn bare compact", { lit: library.filtered }]} aria-haspopup="menu" onclick={(event) => openMenu(event, everything)}><Icon name="filter" /><span class="name">{t("filter.title")}</span></button>

    <div class="grow"></div>
    {#if inTrash && library.shown.length}<button class="btn" onclick={emptyTrash}><Icon name="trash" />{t("clip.emptyTrash")}</button>{/if}
    <span class="num minor faint total">{tn("library.count", library.shown.length)}</span>
    <button class="btn icon bare" aria-label="{t('sort.title')}: {t(`sort.by.${library.sort}`)}" {@attach tip(t(`sort.by.${library.sort}`))} onclick={(event) => openMenu(event, sortItems, { end: true })}><Icon name="sort" /></button>
    <div class="size" {@attach tip(t("library.size"))}><Slider value={library.size} min={180} max={440} step={10} label={t("library.size")} oninput={(size) => (library.size = size)} /></div>
    <label class="search">
      <Icon name="search" size={16} />
      <input
        bind:this={search}
        class="grow"
        type="search"
        placeholder={t("library.search")}
        aria-label={t("library.search")}
        spellcheck="false"
        value={filter.text}
        oninput={(event) => library.narrow({ text: event.currentTarget.value })}
        onkeydown={(event) => {
          if (event.key === "Escape") {
            event.stopPropagation();
            library.narrow({ text: "" });
            event.currentTarget.blur();
          }
        }}
      />
    </label>
  {/if}
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
    height: 54px;
    padding: 0 16px 0 10px;
    container-type: inline-size;
  }
  .count {
    margin-inline-start: 4px;
  }
  .filters {
    display: flex;
    gap: 2px;
    min-width: 0;
  }
  .filter {
    display: flex;
    align-items: center;
    height: var(--control);
    border-radius: var(--r1);
    color: var(--dim);
    font-weight: 550;
    transition:
      background var(--quick),
      color var(--quick);
  }
  .filter:hover {
    background: var(--raised);
    color: var(--text);
  }
  .filter button {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 100%;
    max-width: 180px;
    padding-inline: 9px 7px;
    border-radius: inherit;
    white-space: nowrap;
  }
  .filter.on {
    background: var(--accent-soft);
    color: var(--text);
  }
  .filter.on button:first-child > :global(svg) {
    color: var(--accent-text);
  }
  .filter .off {
    padding: 0 8px 0 4px;
    color: var(--dim);
  }
  .filter .off:hover {
    color: var(--text);
  }
  .lit {
    color: var(--accent-text);
  }
  .starred {
    color: var(--star);
  }
  .compact {
    display: none;
  }
  .total {
    margin-inline-end: 4px;
    white-space: nowrap;
  }
  .size {
    width: 84px;
    margin: 0 6px;
    --slider-ground: var(--stage);
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 0 1 210px;
    min-width: 120px;
    height: var(--control);
    padding: 0 10px;
    border-radius: var(--r1);
    background: var(--card);
    color: var(--faint);
  }
  .search:focus-within {
    outline: 2px solid var(--accent-line);
    outline-offset: -2px;
  }
  .search input {
    width: 0;
    border: 0;
    padding: 0;
    background: none;
    outline: none;
    color: var(--text);
    user-select: text;
    -webkit-user-select: text;
  }
  .search input::placeholder {
    color: var(--faint);
    opacity: 1;
  }
  @container (max-width: 1090px) {
    .filters {
      display: none;
    }
    .compact {
      display: inline-flex;
    }
  }
  @container (max-width: 640px) {
    .total,
    .size,
    .name {
      display: none;
    }
    .btn {
      padding: 0 10px;
    }
  }
</style>
