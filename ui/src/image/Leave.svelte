<script lang="ts">
  // Something was changed and not saved.
  import Modal from "../components/Modal.svelte";
  import { t } from "../lib/i18n.svelte";
  import { studio } from "./studio.svelte";

  let { then, onclose }: { then: () => void; /** `left` is false if everything stays as it is. */ onclose: (left: boolean) => void } = $props();
  /** Closing takes this question away and its `then` with it, so that is kept first. */
  function leave() {
    const next = then;
    onclose(true);
    next();
  }
  async function save() {
    if (await studio.save()) leave();
  }
</script>

<Modal title={t("image.leaveTitle")} width={440} onclose={() => onclose(false)}>
  <p class="dim">{t(studio.clip ? "image.leaveText" : "image.leaveNew")}</p>
  {#snippet footer()}
    <button class="btn bare" onclick={() => onclose(false)}>{t("action.cancel")}</button>
    <button class="btn" onclick={leave}>{t("image.discard")}</button>
    <!-- svelte-ignore a11y_autofocus -->
    <button class="btn main" autofocus disabled={studio.busy === "save"} onclick={save}>{t("action.save")}</button>
  {/snippet}
</Modal>
