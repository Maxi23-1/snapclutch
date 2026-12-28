<script lang="ts">
  import Select from "../../components/Select.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import type { Settings } from "../../lib/api";
  import { LANGUAGES, setLanguage, t } from "../../lib/i18n.svelte";
  import { saveSettings } from "../../lib/state.svelte";
  import Card from "../Card.svelte";
  import Row from "../Row.svelte";

  let { settings }: { settings: Settings } = $props();
  const languages = $derived([{ value: null as string | null, label: t("language.system") }, ...Object.entries(LANGUAGES).map(([value, label]) => ({ value, label }))]);
  const SWITCHES = ["startWithSystem", "startHidden", "closeToTray", "keepWindowReady", "checkUpdates"] as const;
</script>

<Card>
  <Row id="language"><div style:width="200px"><Select value={settings.language} options={languages} label={t("set.language")} onchange={(language) => (setLanguage(language), saveSettings({ language }))} /></div></Row>
</Card>
<Card>
  {#each SWITCHES as id (id)}
    <Row {id}><Toggle on={settings[id]} disabled={(id === "startHidden" && !settings.startWithSystem) || (id === "keepWindowReady" && !settings.closeToTray)} label={t(`set.${id}`)} onchange={(on) => saveSettings({ [id]: on })} /></Row>
  {/each}
</Card>
