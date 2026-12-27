<script lang="ts">
  import GameIcon from "../components/GameIcon.svelte";
  import Icon from "../components/Icon.svelte";
  import { trash, restore, deleteForever, saveAs, openInEditor, toggleAlbum } from "../lib/actions";
  import type { LibraryClip } from "../lib/api";
  import { call } from "../lib/bridge";
  import { bytes, clock, codecName, dateTime, fine, span } from "../lib/format";
  import { number, t } from "../lib/i18n.svelte";
  import { openMenu } from "../lib/menu.svelte";
  import type { Cut } from "../lib/sheets.svelte";
  import { app, attempt, updateClip } from "../lib/state.svelte";
  import { tintOf } from "../lib/tint.svelte";
  import { tip } from "../lib/tip.svelte";
  import { albumItems, clipMenu, gameItems } from "../library/menus";
  import ShareButton from "../share/ShareButton.svelte";
  import type { Player } from "./player.svelte";

  let { clip, cut, player, onclose, onleave }: { clip: LibraryClip; cut: Cut; player: Player; onclose: () => void; /** Before the clip disappears. */ onleave: () => void } = $props();

  const video = $derived(clip.kind !== "screenshot");
  const game = $derived(clip.game ? app.gameById.get(clip.game) : undefined);
  const albums = $derived(app.albums.filter((album) => clip.albums.includes(album.id)));

  function rename(event: Event) {
    const title = (event.currentTarget as HTMLInputElement).value.trim();
    if (title && title !== clip.title) updateClip(clip.id, { title });
    else (event.currentTarget as HTMLInputElement).value = clip.title;
  }
  const changeMarker = (at: number, label: string) => updateClip(clip.id, { markers: clip.markers.map((marker) => (marker.at === at ? { ...marker, label } : marker)) });
  const removeMarker = (at: number) => updateClip(clip.id, { markers: clip.markers.filter((marker) => marker.at !== at) });
</script>

<div class="details" style={tintOf(clip.game)}>
  <div class="top">
    <input class="title grow" aria-label={t("clip.title")} dir="auto" value={clip.title} maxlength="160" spellcheck="false" onchange={rename} onkeydown={(event) => (event.key === "Enter" || event.key === "Escape") && (event.stopPropagation(), event.currentTarget.blur())} />
    <button class={["btn icon bare", { on: clip.favorite }]} aria-pressed={clip.favorite} aria-label={t("clip.favorite")} {@attach tip(clip.favorite ? t("clip.unfavorite") : t("clip.favorite"), "KeyF")} onclick={() => updateClip(clip.id, { favorite: !clip.favorite })}><Icon name={clip.favorite ? "starFull" : "star"} /></button>
    <button class="btn icon bare" aria-label={t("action.close")} {@attach tip(t("action.close"), "Escape")} onclick={onclose}><Icon name="close" /></button>
  </div>

  <div class="scroll">
    <section>
      <h3 class="label">{t("detail.game")}</h3>
      <button class="pick" aria-haspopup="menu" onclick={(event) => openMenu(event, () => gameItems([clip.id]))}><GameIcon id={clip.game} size={22} /><span class="grow cut">{game?.name ?? t("clip.noGame")}</span><Icon name="chevron" size={16} /></button>
    </section>
    <section>
      <h3 class="label">{t("detail.albums")}</h3>
      <div class="chips">
        {#each albums as album (album.id)}
          <span class="chip"><span class="cut" dir="auto">{album.name}</span><button aria-label={t("filter.remove", { name: album.name })} onclick={() => toggleAlbum([clip.id], album.id)}><Icon name="close" size={12} /></button></span>
        {/each}
        <button class="chip add" onclick={(event) => openMenu(event, () => albumItems([clip.id]))}><Icon name="plus" size={14} />{t("action.add")}</button>
      </div>
    </section>
    {#if video}
      <section>
        <h3 class="label">{t("detail.markers")}</h3>
        {#each clip.markers.toSorted((a, b) => a.at - b.at) as marker (marker.at)}
          <div class="marker">
            <button class="num" onclick={() => player.seek(marker.at)}>{fine(marker.at)}</button>
            <input class="grow" value={marker.label} placeholder={t("player.marker")} aria-label={t("player.markerAt", { time: clock(marker.at) })} maxlength="80" onchange={(event) => changeMarker(marker.at, event.currentTarget.value.trim())} onkeydown={(event) => event.key === "Enter" && event.currentTarget.blur()} />
            <button class="x" aria-label="{t('action.remove')}: {t('player.markerAt', { time: clock(marker.at) })}" onclick={() => removeMarker(marker.at)}><Icon name="close" size={13} /></button>
          </div>
        {:else}<p class="faint minor">{t("detail.noMarkers")}</p>{/each}
      </section>
    {/if}
    <section>
      <h3 class="label">{t("player.details")}</h3>
      <dl>
        <div><dt>{t("detail.recorded")}</dt><dd>{dateTime(clip.created)}</dd></div>
        {#if video}<div><dt>{t("detail.length")}</dt><dd>{span(clip.duration)}</dd></div>{/if}
        <div><dt>{t("detail.size")}</dt><dd>{bytes(clip.bytes)}</dd></div>
        <div><dt>{t("detail.picture")}</dt><dd>{clip.width} × {clip.height}{video ? `, ${number(clip.fps)} fps` : ""}</dd></div>
        {#if video}<div><dt>{t("detail.format")}</dt><dd>{codecName(clip.codec)}</dd></div>{/if}
      </dl>
      <button class="file minor" {@attach tip(t(`clip.reveal.${app.platform}`))} onclick={() => attempt(call("reveal_clip", { id: clip.id }))}><Icon name="folder" size={16} /><span class="cut">{clip.path.split(/[\\/]/).at(-1)}</span></button>
    </section>
  </div>

  <div class="foot">
    {#if clip.trashed === null}
      <ShareButton {cut} shorten={(seconds) => player.shorten(seconds)} />
      {#if video}<button class="btn wide" onclick={() => openInEditor(clip)}><Icon name="editor" />{t("clip.edit")}</button>{/if}
      <div class="row">
        <button class="btn grow" onclick={() => saveAs(cut)}><Icon name="save" />{t("action.saveAs")}</button>
        <button class="btn icon" aria-label={t("clip.trash")} {@attach tip(t("clip.trash"), "Delete")} onclick={() => (onleave(), trash([clip.id]))}><Icon name="trash" /></button>
        <button class="btn icon" aria-label={t("action.more")} aria-haspopup="menu" onclick={(event) => openMenu(event, () => clipMenu([clip.id]).slice(1), { end: true })}><Icon name="more" /></button>
      </div>
    {:else}
      <button class="btn main wide" onclick={() => restore([clip.id])}><Icon name="reset" />{t("clip.restore")}</button>
      <button class="btn danger wide" onclick={() => (onleave(), deleteForever([clip.id]))}><Icon name="trash" />{t("clip.deleteForever")}</button>
    {/if}
  </div>
</div>

<style>
  .details {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: linear-gradient(to bottom, color-mix(in srgb, var(--tint, var(--chrome)) 17%, var(--chrome)), var(--chrome) 210px);
    border-inline-start: 1px solid var(--line);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 12px 12px 6px;
  }
  .title {
    height: 38px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--r1);
    background: none;
    font-size: 16px;
    font-weight: 660;
    text-overflow: ellipsis;
    user-select: text;
    -webkit-user-select: text;
    transition: background var(--quick);
  }
  .title:hover {
    background: var(--card);
  }
  .title:focus {
    background: var(--raised);
    outline: 2px solid var(--accent-line);
    outline-offset: -2px;
  }
  .on,
  .on:hover {
    color: var(--star);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    padding: 4px 20px 18px;
    overflow-y: auto;
  }
  section {
    padding-top: 16px;
  }
  .label {
    margin-bottom: 7px;
  }
  .pick,
  .file {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: var(--control);
    padding: 0 8px;
    border-radius: var(--r1);
    background: var(--card);
    font-weight: 550;
    transition: background var(--quick);
  }
  .pick:hover,
  .file:hover {
    background: var(--raised);
  }
  .pick > :global(svg:last-child) {
    color: var(--dim);
  }
  .file {
    margin-top: 12px;
    color: var(--dim);
    font-weight: 450;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    height: 28px;
    padding: 0 10px;
    border-radius: var(--r1);
    background: var(--raised);
    font-size: 13px;
    font-weight: 530;
  }
  .chip button {
    padding: 6px 4px;
    margin-inline-end: -6px;
    color: var(--dim);
  }
  .chip button:hover {
    color: var(--text);
  }
  .add {
    background: none;
    box-shadow: inset 0 0 0 1px var(--edge);
    color: var(--dim);
  }
  .add:hover {
    color: var(--text);
    background: var(--card);
  }
  .marker {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
  }
  .marker .num {
    padding: 3px 7px;
    border-radius: calc(var(--round) * 8px);
    background: color-mix(in srgb, var(--marker) 17%, transparent);
    color: var(--marker);
    font-size: 12.5px;
    font-weight: 600;
  }
  .marker .num:hover {
    background: color-mix(in srgb, var(--marker) 28%, transparent);
  }
  .marker input {
    height: 26px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--r1);
    background: none;
    user-select: text;
    -webkit-user-select: text;
  }
  .marker input:hover {
    background: var(--card);
  }
  .marker input:focus {
    outline: 2px solid var(--accent-line);
    outline-offset: -2px;
  }
  .marker input::placeholder {
    color: var(--faint);
    opacity: 1;
  }
  .x {
    padding: 6px;
    color: var(--faint);
    opacity: 0;
  }
  .marker:hover .x,
  .x:focus-visible {
    opacity: 1;
  }
  dl {
    display: grid;
    gap: 6px;
    font-size: 13px;
  }
  dl div {
    display: flex;
    justify-content: space-between;
    gap: 14px;
  }
  dt {
    color: var(--dim);
  }
  dd {
    text-align: end;
  }
  .foot {
    display: grid;
    gap: 8px;
    padding: 14px 20px 18px;
    border-top: 1px solid var(--line);
  }
  .wide {
    width: 100%;
  }
  .foot .row {
    gap: 8px;
  }
</style>
