<script lang="ts">
  import Empty from "../components/Empty.svelte";
  import GameIcon from "../components/GameIcon.svelte";
  import Icon from "../components/Icon.svelte";
  import type { GameInfo } from "../lib/api";
  import { ago } from "../lib/format";
  import { t, tn } from "../lib/i18n.svelte";
  import { searchKey } from "../lib/keys";
  import { nav } from "../lib/nav.svelte";
  import { sheets } from "../lib/sheets.svelte";
  import { app } from "../lib/state.svelte";
  import { tintOf } from "../lib/tint.svelte";
  import { tip } from "../lib/tip.svelte";
  import GameDetail from "../games/GameDetail.svelte";

  let query = $state("");
  const plain = (text: string) => text.toLowerCase();
  const rank = (game: GameInfo) => (game.running ? Infinity : (game.lastPlayed ?? 0));
  const shown = $derived(app.games.filter((game) => plain(game.name).includes(plain(query.trim()))).sort((a, b) => rank(b) - rank(a) || a.name.localeCompare(b.name)));
  const picked = $derived(nav.now.game ? app.gameById.get(nav.now.game) : undefined);
  /** Without a choice, the one that is running or was played last. Small windows show the list first. */
  const usual = app.games.toSorted((a, b) => rank(b) - rank(a))[0]?.id;
  const game = $derived(picked ?? (usual ? app.gameById.get(usual) : undefined));

  const about = (game: GameInfo) =>
    [game.ignored ? t("game.ignored") : null, game.clips ? tn("library.count", game.clips) : null, game.lastPlayed ? ago(game.lastPlayed) : t("game.never")].filter(Boolean).join(" · ");
</script>

<aside class={{ alone: !picked }}>
  <div class="top">
    <label class="search"><Icon name="search" size={16} /><input type="search" bind:value={query} placeholder={t("game.search")} aria-label={t("game.search")} spellcheck="false" {@attach searchKey} /></label>
    <button class="btn icon" aria-label={t("game.add")} {@attach tip(t("game.add"))} onclick={() => (sheets.open = { type: "game" })}><Icon name="plus" /></button>
  </div>
  <ul>
    {#each shown as one (one.id)}
      <li>
        <button class="item" style={tintOf(one.id)} aria-current={one.id === game?.id ? "page" : undefined} onclick={() => nav.go({ page: "games", game: one.id })}>
          <GameIcon id={one.id} size={30} />
          <span class="grow"><span class="name"><strong class="cut">{one.name}</strong>{#if one.running}<i role="img" aria-label={t("game.playing")}></i>{/if}</span><small class="faint cut">{about(one)}</small></span>
          {#if one.record}<span class="own changed" role="img" aria-label={t("game.own")} {@attach tip(t("game.own"))}><Icon name="settings" size={15} /></span>{/if}
          {#if one.ignored}<span class="own"><Icon name="off" size={15} /></span>{/if}
        </button>
      </li>
    {:else}
      <li class="none dim minor">{t("game.noneText")}</li>
    {/each}
  </ul>
</aside>

<section class={{ alone: !picked }}>
  {#if game}
    {#key game.id}<GameDetail {game} />{/key}
  {:else}
    <Empty icon="games" title={t("game.choose")} text={t("game.chooseText")}>
      <button class="btn" onclick={() => (sheets.open = { type: "game" })}><Icon name="plus" />{t("game.add")}</button>
    </Empty>
  {/if}
</section>

<style>
  aside {
    display: flex;
    flex-direction: column;
    flex: none;
    width: 278px;
  }
  .top {
    display: flex;
    gap: 6px;
    padding: 10px 12px 8px 6px;
  }
  .search {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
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
    flex: 1;
    width: 0;
    border: 0;
    padding: 0;
    background: none;
    outline: none;
    color: var(--text);
    user-select: text;
    -webkit-user-select: text;
  }
  ul {
    flex: 1;
    min-height: 0;
    padding: 0 12px 14px 4px;
    overflow-y: auto;
  }
  .item {
    height: 50px;
    margin-bottom: 1px;
  }
  .item .grow {
    display: grid;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }
  strong {
    color: var(--text);
    font-weight: 600;
  }
  small {
    font-size: 12.5px;
    font-weight: 400;
  }
  i {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--good);
  }
  .own {
    color: var(--faint);
  }
  .changed {
    color: var(--accent-text);
  }
  .none {
    padding: 8px 12px;
  }
  section {
    flex: 1;
    min-width: 0;
    background: var(--stage);
    border-start-start-radius: var(--r3);
    overflow: hidden;
  }
  @media (max-width: 860px) {
    aside:not(.alone) {
      display: none;
    }
    aside.alone {
      flex: 1;
      width: auto;
    }
    section.alone {
      display: none;
    }
  }
</style>
