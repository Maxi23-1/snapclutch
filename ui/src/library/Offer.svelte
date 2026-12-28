<script module lang="ts">
  const DONE = "marks.offered";
  /** A recording is offered once, and only while it is still fresh in mind. */
  const FRESH = 24 * 60 * 60 * 1000;
</script>

<script lang="ts">
  // After a recording with bookmarks: look through them right away? The window may have been closed while it was
  // made, so this waits here until somebody has seen it.
  import Icon from "../components/Icon.svelte";
  import { openClip } from "../lib/actions";
  import { clock } from "../lib/format";
  import { t, tn } from "../lib/i18n.svelte";
  import { app } from "../lib/state.svelte";
  import { tip } from "../lib/tip.svelte";
  import Moment from "../components/Moment.svelte";
  import { address } from "../lib/bridge";

  let done = $state(localStorage.getItem(DONE));
  const last = $derived(app.clips.find((clip) => clip.kind === "recording" && clip.trashed === null));
  const offered = $derived(last && last.markers.length && last.id !== done && Date.now() - last.created < FRESH ? last : null);
  function finish(id: string) {
    done = id;
    localStorage.setItem(DONE, id);
  }
</script>

{#if offered}
  {const first = $derived(offered.markers.toSorted((a, b) => a.at - b.at))}
  <div class="offer" role="status">
    <span class="pictures" aria-hidden="true">{#each first.slice(0, 3) as marker (marker.at)}<span><Moment src={address(`clip/${offered.id}`)} at={marker.at} /></span>{/each}</span>
    <div class="grow"><strong class="cut">{tn("mark.offer", offered.markers.length)}</strong><small class="dim cut">{offered.title} · {clock(offered.duration)}</small></div>
    <button class="btn main" onclick={() => (finish(offered.id), openClip(offered.id, first[0].at))}><Icon name="marker" size={16} />{t("mark.look")}</button>
    <button class="btn icon bare" aria-label={t("action.close")} {@attach tip(t("action.close"))} onclick={() => finish(offered.id)}><Icon name="close" size={16} /></button>
  </div>
{/if}

<style>
  .offer {
    display: flex;
    align-items: center;
    gap: 14px;
    flex: none;
    margin: 0 20px 10px;
    padding: 9px 9px 9px 12px;
    border-radius: var(--r2);
    background: color-mix(in srgb, var(--marker) 15%, var(--card));
    animation: rise var(--slow) var(--ease);
  }
  .pictures {
    display: flex;
    gap: 5px;
  }
  .pictures span {
    width: 64px;
    height: 36px;
    border-radius: 5px;
    background: var(--raised);
    overflow: hidden;
  }
  strong,
  small {
    display: block;
  }
  strong {
    font-weight: 620;
  }
  @media (max-width: 1100px) {
    .pictures {
      display: none;
    }
  }
</style>
