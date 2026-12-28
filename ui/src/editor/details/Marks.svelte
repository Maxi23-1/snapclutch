<script lang="ts">
  // The bookmarks of the video, with what is seen at each.
  import Bookmarks from "../../components/Bookmarks.svelte";
  import { address } from "../../lib/bridge";
  import { t } from "../../lib/i18n.svelte";
  import { AFTER, BEFORE } from "../../lib/marks";
  import { editor } from "../editor.svelte";
  import { mediaOf, shownAt, sourceTime } from "../scene";
  import Part from "./Part.svelte";

  const markers = $derived(editor.project!.markers);
  /** The highest recording at that moment. Texts over it do not matter for finding a place again. */
  function picture(at: number) {
    for (const { clip } of shownAt(editor.project!, at).toReversed()) {
      const media = mediaOf(clip, editor.media);
      if (media?.kind === "video") return { src: address(`media/${media.id}`), at: sourceTime(clip, at, media.duration) };
    }
    return null;
  }
</script>

<Part id="marks" title={t("detail.markers")}>
  <Bookmarks
    {markers}
    now={editor.now}
    {picture}
    clipLabel={t("mark.range")}
    onjump={(at) => editor.go(at, true)}
    onchange={(markers) => editor.patch({ markers })}
    onclip={({ at }) => (editor.setRange({ from: Math.max(0, at - BEFORE), to: Math.min(editor.length, at + AFTER), tracks: null }), editor.go(Math.max(0, at - BEFORE), true))}
  />
</Part>
