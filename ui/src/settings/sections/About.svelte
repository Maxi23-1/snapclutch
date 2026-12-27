<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import Logo from "../../components/Logo.svelte";
  import type { Commands, Hardware, Settings } from "../../lib/api";
  import { call } from "../../lib/bridge";
  import { bytes, codecName, encoderName } from "../../lib/format";
  import { number, t } from "../../lib/i18n.svelte";
  import { app, attempt, saveSettings } from "../../lib/state.svelte";
  import Card from "../Card.svelte";
  import Row from "../Row.svelte";

  let { settings: _ }: { settings: Settings } = $props();
  const HOME = "https://github.com/Maxi23-1/snapclutch";

  let hardware = $state.raw<Hardware | null>(null);
  let testing = $state(false);
  async function look(test: boolean) {
    testing = test;
    hardware = (await attempt(call("hardware", { test }))) ?? hardware;
    testing = false;
  }
  look(false);

  let update = $state.raw<Commands["check_update"][1] | undefined>(undefined);
  let checking = $state(false);
  async function check() {
    checking = true;
    update = await attempt(call("check_update"));
    checking = false;
  }

  const facts = $derived<[string, string[]][]>(
    hardware
      ? [
          [t("hardware.cpu"), [hardware.cpu]],
          [t("hardware.gpu"), hardware.gpus.map((gpu) => `${gpu.name}${gpu.memory && !gpu.integrated ? `, ${bytes(gpu.memory * 1024 * 1024)}` : ""}`)],
          [t("hardware.memory"), [bytes(hardware.memory * 1024 * 1024)]],
          [t("hardware.screens"), hardware.monitors.map((one) => `${one.width} × ${one.height}, ${number(one.refresh)} Hz`)],
          [t("hardware.encoders"), hardware.encoders.filter((one) => one.tested).map((one) => `${codecName(one.codec)}, ${encoderName(one.kind)}${one.speed ? ` · ${t("hardware.speed", { fps: number(one.speed) })}` : ""}`)],
        ]
      : [],
  );
</script>

<Card>
  <div class="brand">
    <Logo size={44} />
    <div class="grow"><h2>Snapclutch</h2><p class="dim num">{t("about.version", { version: app.version })}</p></div>
    <button class="btn bare" onclick={() => call("open_link", { url: HOME })}><Icon name="external" size={16} />{t("about.source")}</button>
    <button class="btn bare" onclick={() => call("open_link", { url: `${HOME}/issues` })}><Icon name="external" size={16} />{t("about.report")}</button>
  </div>
  <Row id="version" note={update ? t("about.new", { version: update.version }) + ". " + update.notes : update === null ? t("about.newest") : undefined}>
    {#if update}<button class="btn main" onclick={() => attempt(call("install_update"))}><Icon name="import" />{t("about.install")}</button>
    {:else}<button class="btn" disabled={checking} onclick={check}>{t("about.check")}</button>{/if}
  </Row>
</Card>
<Card>
  <Row id="hardware">
    <button class="btn" disabled={testing} onclick={() => look(true)}>{testing ? t("hardware.testing") : t("hardware.test")}</button>
    {#snippet below()}
      <dl class="num">
        {#each facts as [name, values] (name)}<div><dt>{name}</dt><dd>{#each values as value, at (at)}<span>{value}</span>{/each}</dd></div>{/each}
      </dl>
    {/snippet}
  </Row>
  <Row id="tours"><button class="btn" onclick={() => saveSettings({ seen: [], welcomed: false })}>{t("about.tours")}</button></Row>
</Card>

<style>
  .brand {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 14px;
    padding: 20px;
    border-bottom: 1px solid var(--line);
  }
  .brand .btn + .btn {
    margin-inline-start: -10px;
  }
  dl {
    display: grid;
    gap: 7px;
  }
  dl div {
    display: grid;
    grid-template-columns: 130px 1fr;
    gap: 12px;
  }
  dt {
    color: var(--dim);
  }
  dd {
    display: grid;
  }
</style>
