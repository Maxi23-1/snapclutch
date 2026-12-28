<script lang="ts">
  import Icon, { type IconName } from "../components/Icon.svelte";
  import GameIcon from "../components/GameIcon.svelte";
  import { deleteAlbum, importFiles, newAlbum, renameAlbum, snip, snipVideo, takeScreenshot } from "../lib/actions";
  import type { Storage } from "../lib/api";
  import { call } from "../lib/bridge";
  import { drag } from "../lib/drag.svelte";
  import { bytes } from "../lib/format";
  import { number, t, type Key } from "../lib/i18n.svelte";
  import { library, NO_FILTER } from "../lib/library.svelte";
  import { openContextMenu, openMenu, type MenuItem } from "../lib/menu.svelte";
  import { nav } from "../lib/nav.svelte";
  import { app } from "../lib/state.svelte";
  import { tintOf } from "../lib/tint.svelte";
  import { tip } from "../lib/tip.svelte";

  const SHELVES: [string, IconName, Key, string?][] = [
    ["all", "all", "shelf.all"],
    ["favorites", "star", "shelf.favorites", "--star"],
    ["recordings", "recording", "shelf.recordings", "--recording"],
    ["screenshots", "screenshot", "shelf.screenshots", "--shot"],
    ["exports", "export", "shelf.exports", "--export"],
    ["trash", "trash", "shelf.trash"],
  ];

  const more = (): MenuItem[] => [
    { label: t("library.import"), icon: "import", colour: "--import", run: () => void importFiles() },
    { label: t("shell.screenshot"), icon: "screenshot", colour: "--shot", divided: true, run: () => void takeScreenshot() },
    { label: t("shell.snip"), icon: "snip", colour: "--shot", run: () => void snip() },
    { label: t("hotkey.snipVideo"), icon: "snipVideo", colour: "--recording", disabled: app.recording.stats?.recording != null, run: () => void snipVideo() },
  ];

  /** Everything is counted in one go, because there may be very many clips. */
  const counts = $derived.by(() => {
    const found: Record<string, number> = {};
    const add = (name: string) => (found[name] = (found[name] ?? 0) + 1);
    for (const clip of app.clips) {
      if (clip.trashed !== null) {
        add("trash");
        continue;
      }
      add("all");
      if (clip.favorite) add("favorites");
      if (clip.kind !== "replay" && clip.kind !== "imported") add(`${clip.kind}s`);
      if (clip.game) add(`game:${clip.game}`);
      for (const album of clip.albums) add(`album:${album}`);
    }
    return found;
  });
  const games = $derived(
    app.games.filter((game) => counts[`game:${game.id}`]).sort((a, b) => counts[`game:${b.id}`] - counts[`game:${a.id}`]),
  );
  const onlyGame = $derived(library.filter.games.length === 1 ? library.filter.games[0] : null);

  function open(shelf: string) {
    library.clear();
    library.filter = NO_FILTER;
    library.scroll = 0;
    nav.go({ page: "library", shelf });
  }

  function openGame(id: string) {
    const same = onlyGame === id;
    if (library.shelf === "trash") open("all");
    library.clear();
    library.narrow({ games: same ? [] : [id] });
  }

  const albumMenu = (id: string): MenuItem[] => [
    { label: t("album.rename"), icon: "pencil", run: () => renameAlbum(id) },
    { label: t("album.delete"), icon: "trash", danger: true, run: () => deleteAlbum(id) },
  ];

  let storage = $state.raw<Storage | null>(null);
  $effect(() => {
    void app.clips;
    // After a burst of changes, not after each.
    const timer = setTimeout(() => call("storage").then((now) => (storage = now)).catch(() => {}), 300);
    return () => clearTimeout(timer);
  });
  const limit = $derived(app.settings.storageLimit * 1024 ** 3);
  /** The limit is only for the clips. */
  const used = $derived(storage ? storage.clipsBytes + (limit ? 0 : storage.trashBytes) : 0);
  /** Of the limit if there is one, or of what this drive could still hold. */
  const share = $derived(storage ? used / (limit || used + storage.freeBytes) : 0);
</script>

<nav aria-label={t("page.library")}>
  <div class="scroll">
    <ul>
      {#each SHELVES as [shelf, icon, name, colour] (shelf)}
        <li>
          <button class="item" style:--sign={colour && `var(${colour})`} aria-current={library.shelf === shelf && !onlyGame ? "page" : undefined} onclick={() => open(shelf)}>
            <Icon name={icon} /><span class="grow cut">{t(name)}</span>
            {#if counts[shelf]}<span class="num count">{number(counts[shelf])}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>

    <div class="head">
      <h3 class="label grow">{t("album.title")}</h3>
      <button class="btn icon bare" aria-label={t("album.new")} {@attach tip(t("album.new"))} onclick={() => newAlbum()}><Icon name="plus" size={16} /></button>
    </div>
    {#if app.albums.length}
      <ul>
        {#each app.albums as album (album.id)}
          <li class="album">
            <button
              class={["item", { target: drag.album === album.id }]}
              data-album={album.id}
              aria-current={library.shelf === `album:${album.id}` ? "page" : undefined}
              onclick={() => open(`album:${album.id}`)}
              oncontextmenu={(event) => openContextMenu(event, () => albumMenu(album.id))}
            >
              <Icon name="album" /><span class="grow cut" dir="auto">{album.name}</span>
              {#if counts[`album:${album.id}`]}<span class="num count">{number(counts[`album:${album.id}`])}</span>{/if}
            </button>
            <button class="btn icon bare more" aria-label={t("action.more")} onclick={(event) => openMenu(event, () => albumMenu(album.id))}><Icon name="more" size={16} /></button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="hint faint minor">{t("album.hint")}</p>
    {/if}

    {#if games.length}
      <div class="head"><h3 class="label">{t("page.games")}</h3></div>
      <ul>
        {#each games as game (game.id)}
          <li>
            <button class="item" style={tintOf(game.id)} aria-pressed={onlyGame === game.id} aria-current={onlyGame === game.id ? "true" : undefined} onclick={() => openGame(game.id)}>
              <GameIcon id={game.id} size={18} /><span class="grow cut">{game.name}</span>
              <span class="num count">{number(counts[`game:${game.id}`])}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="foot">
    <button class="item" aria-haspopup="menu" onclick={(event) => openMenu(event, more)}><Icon name="plus" /><span class="cut">{t("action.add")}</span></button>
    {#if storage}
      <button class="storage" onclick={() => nav.go({ page: "settings", section: "storage" })} aria-label="{t('library.storage')}: {bytes(used)}">
        <span class={["bar", { full: share > 0.92 }]}><i style:transform="scaleX({Math.max(0.01, Math.min(1, share))})"></i></span>
        <span class="num minor dim">{limit ? t("library.ofLimit", { used: bytes(used), limit: bytes(limit) }) : t("library.used", { used: bytes(used), free: bytes(storage.freeBytes) })}</span>
      </button>
    {/if}
  </div>
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    padding: 6px 10px 12px 4px;
    overflow-y: auto;
  }
  li {
    margin-bottom: 1px;
  }
  .item[style*="--sign"] > :global(svg) {
    color: var(--sign);
  }
  .count {
    color: var(--faint);
    font-size: 12.5px;
  }
  .head {
    display: flex;
    align-items: center;
    min-height: 30px;
    margin-top: 16px;
    padding-inline-start: 10px;
  }
  .head .btn {
    width: 30px;
    height: 28px;
  }
  .hint {
    padding: 2px 10px;
    text-wrap: pretty;
  }
  .album {
    position: relative;
  }
  .more {
    position: absolute;
    inset-inline-end: 2px;
    top: 2px;
    width: 28px;
    height: calc(var(--row) - 4px);
    opacity: 0;
    background: var(--card);
  }
  .album:hover .more,
  .more:focus-visible {
    opacity: 1;
  }
  .target {
    background: var(--raised);
    color: var(--text);
    box-shadow: inset 0 0 0 2px var(--accent-line);
  }
  .foot {
    padding: 8px 10px 12px 4px;
    border-top: 1px solid var(--line);
  }
  .storage {
    display: grid;
    gap: 6px;
    width: 100%;
    padding: 8px 10px 4px;
    border-radius: var(--r1);
  }
  .storage:hover span {
    color: var(--text);
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--hover);
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--accent-fill);
    transform-origin: left;
  }
  .full i {
    background: var(--recording);
  }
  :global([dir="rtl"]) .bar i {
    transform-origin: right;
  }
</style>
