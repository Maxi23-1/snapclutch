<script lang="ts">
  // Clips of the library and files of the project. They are dragged to the timeline, or added with a click.
  import Icon from "../../components/Icon.svelte";
  import type { LibraryClip, Media } from "../../lib/api";
  import { address } from "../../lib/bridge";
  import { clock } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { openContextMenu } from "../../lib/menu.svelte";
  import { app } from "../../lib/state.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { carry } from "../carry";
  import { keysOf, pick } from "../commands";
  import { editor, type Spot } from "../editor.svelte";
  import type { Landing } from "../ui.svelte";
  import Panel from "./Panel.svelte";

  let query = $state("");
  /** Drawing thousands of cards would take longer than anybody looks at them. */
  let most = $state(60);
  const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const has = (text: string) => plain(text).includes(plain(query.trim()));

  const mine = $derived((editor.project?.media ?? []).filter((media) => has(media.name)));
  const clips = $derived(app.clips.filter((clip) => clip.trashed === null && (has(clip.title) || (clip.game && has(app.gameById.get(clip.game)?.name ?? "")))));

  const spot = ({ at, track, side }: Landing): Spot => ({ at, track, side });
  function placeMedia(media: Media, at?: Landing) {
    const only = at?.side === "sounds" && media.kind === "video" ? "sound" : undefined;
    editor.place(media, at ? { at: at.at, track: at.track, only } : {});
  }
  const addClip = (clip: LibraryClip, at?: Landing) => editor.addClip(clip.id, at ? spot(at) : {});
  const stripOf = (media: Media) => `strip/media:${media.id}?count=1&height=72`;
</script>

<Panel bind:query placeholder={t("editor.searchClips")}>
  {#snippet top()}
    <button class="btn" {@attach tip(t("editor.addFiles"), keysOf("add"))} onclick={pick}><Icon name="import" size={17} />{t("editor.files")}</button>
  {/snippet}

  {#if mine.length}
    <h3>{t("editor.inProject")}</h3>
    <ul class="cards">
      {#each mine as media (media.id)}
        <li>
          <button
            class="card"
            aria-label={t("editor.addNamed", { name: media.name })}
            onpointerdown={(event) => carry(event, { title: media.name, picture: media.kind === "audio" ? null : address(stripOf(media)), duration: media.kind === "image" ? 5 : media.duration, as: media.kind === "audio" ? "sound" : media.kind === "image" ? "picture" : "video" }, (at) => placeMedia(media, at), () => placeMedia(media))}
            onkeydown={(event) => (event.key === "Enter" || event.key === " ") && placeMedia(media)}
          >
            <span class="shot">
              {#if media.kind === "audio"}<Icon name="music" size={24} />{:else}<img src={address(stripOf(media))} alt="" loading="lazy" onerror={(event) => ((event.currentTarget as HTMLImageElement).style.visibility = "hidden")} />{/if}
              {#if media.duration}<span class="time num">{clock(media.duration)}</span>{/if}
            </span>
            <span class="cut" dir="auto">{media.name}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <h3>{t("page.library")}</h3>
  {#if clips.length}
    <ul class="cards">
      {#each clips.slice(0, most) as clip (clip.id)}
        {const isStill = $derived(clip.kind === "screenshot")}
        <li>
          <button
            class="card"
            aria-label={t("editor.addNamed", { name: clip.title })}
            onpointerdown={(event) => carry(event, { title: clip.title, picture: address(`clip-thumb/${clip.id}`), duration: isStill ? 5 : clip.duration, as: isStill ? "picture" : "video" }, (at) => addClip(clip, at), () => addClip(clip))}
            onkeydown={(event) => (event.key === "Enter" || event.key === " ") && addClip(clip)}
            oncontextmenu={(event) => openContextMenu(event, () => [
              { label: t("editor.addEnd"), icon: "plus", run: () => addClip(clip) },
              { label: t("editor.addHere"), icon: "layer", run: () => editor.addClip(clip.id, { at: editor.now, track: null }) },
              { label: t("editor.onlySound"), icon: "music", disabled: isStill || !clip.tracks.length, run: () => editor.addClip(clip.id, { at: editor.now, only: "sound" }) },
            ])}
          >
            <span class="shot"><img src={address(`clip-thumb/${clip.id}`)} alt="" loading="lazy" />{#if !isStill}<span class="time num">{clock(clip.duration)}</span>{/if}</span>
            <span class="cut" dir="auto">{clip.title}</span>
          </button>
        </li>
      {/each}
    </ul>
    {#if clips.length > most}<button class="btn bare more" onclick={() => (most += 120)}>{t("editor.showMore")}</button>{/if}
  {:else}
    <p class="dim minor">{query ? t("editor.noneFound", { query }) : t("editor.noClips")}</p>
  {/if}
</Panel>

<style>
  .more {
    width: 100%;
    margin-top: 10px;
  }
</style>
