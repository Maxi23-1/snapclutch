<script lang="ts">
  // What is wrong with the folder for clips, if anything is.
  import Icon from "../components/Icon.svelte";
  import type { Storage } from "../lib/api";
    import { bytes } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { troubleOf } from "../lib/room";
  import { app } from "../lib/state.svelte";

  let { storage, refused }: { storage: Storage | null; /** A folder that was chosen but cannot be used. */ refused: { folder: string; reason: string } | null } = $props();
  const trouble = $derived(storage && troubleOf(storage, app.settings.record));
</script>

{#if refused}
  <p class="note bad" role="alert"><Icon name="warning" size={18} /><span><strong>{t("folder.refused", { folder: refused.folder })}</strong> {refused.reason} {t("folder.refusedText")}</span></p>
{/if}
{#if trouble && storage}
  <p class={["note", { bad: trouble !== "full" }]} role="alert"><Icon name="warning" size={18} /><span><strong>{t(`folder.${trouble}`, { free: bytes(storage.freeBytes) })}</strong> {t(`folder.${trouble}Text`)}</span></p>
{/if}

<style>
  .note {
    --tone: var(--accent-text);
    display: flex;
    gap: 10px;
    padding: 11px 13px;
    border-radius: var(--r1);
    background: color-mix(in srgb, var(--tone) 13%, transparent);
    text-wrap: pretty;
  }
  .note.bad {
    --tone: var(--bad);
    color: inherit;
  }
  .note :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--tone);
  }
  strong {
    font-weight: 620;
  }
</style>
