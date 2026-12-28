<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import Select from "../../components/Select.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import { emptyTrash } from "../../lib/actions";
  import type { Settings, Storage } from "../../lib/api";
  import { call } from "../../lib/bridge";
  import { chooseFolder } from "../../lib/folder";
  import { bytes } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { app, attempt, saveSettings, toast } from "../../lib/state.svelte";
  import Card from "../Card.svelte";
  import { fileName, PIECES } from "../fileName";
  import FolderNote from "../FolderNote.svelte";
  import Row from "../Row.svelte";

  let { settings }: { settings: Settings } = $props();
  let storage = $state.raw<Storage | null>(null);
  const look = () => attempt(call("storage")).then((now) => (storage = now ?? storage));
  $effect(() => {
    void app.clips;
    look();
  });

  const parts = $derived(
    storage
      ? ([
          ["clips", storage.clipsBytes, "--accent-fill"],
          ["trash", storage.trashBytes, "--faint"],
          ["cache", storage.cacheBytes, "--system"],
        ] as const)
      : [],
  );
  const room = $derived(storage ? storage.clipsBytes + storage.trashBytes + storage.cacheBytes + storage.freeBytes : 1);

  let refused = $state.raw<Awaited<ReturnType<typeof chooseFolder>>>(null);
  async function pick() {
    refused = await chooseFolder();
    look();
  }

  let field = $state<HTMLInputElement | null>(null);
  const example = $derived(fileName(settings.fileName, { game: "Blockhaven", title: t("kind.replay") }, new Date(2026, 11, 24, 21, 32, 40)));
  function insert(piece: string) {
    if (!field) return;
    const [from, to] = [field.selectionStart ?? field.value.length, field.selectionEnd ?? field.value.length];
    const text = `{${piece}}`;
    const before = field.value.slice(0, from);
    const space = before && !/\s$/.test(before) ? " " : "";
    saveSettings({ fileName: before + space + text + field.value.slice(to) });
    field.focus();
  }

  const LIMITS = [0, 10, 25, 50, 100, 250, 500, 1000];
  const limits = $derived([...new Set([...LIMITS, settings.storageLimit])].sort((a, b) => a - b).map((value) => ({ value, label: value ? bytes(value * 1024 ** 3) : t("storage.unlimited") })));

  async function clear() {
    await attempt(call("clear_cache"));
    toast(t("storage.cleared"), { tone: "good" });
    look();
  }
</script>

{#if storage}
  <div class="space num">
    <div class="bar">{#each parts as [name, size, colour] (name)}<i style:width="{(size / room) * 100}%" style:background="var({colour})"></i>{/each}</div>
    <ul>
      {#each parts as [name, size, colour] (name)}<li><b style:background="var({colour})"></b><span class="dim">{t(`storage.${name}`)}</span> {bytes(size)}</li>{/each}
      <li class="free"><span class="dim">{t("storage.free")}</span> {bytes(storage.freeBytes)}</li>
    </ul>
  </div>
{/if}
<Card>
  <Row id="clipsFolder" stacked>
    <div class="row">
      <div class="path grow" dir="ltr"><Icon name="folder" /><span class="cut">{settings.clipsFolder ?? storage?.folder ?? ""}</span></div>
      <button class="btn" onclick={pick}>{t("folder.choose")}</button>
    </div>
    <FolderNote {storage} {refused} />
  </Row>
  <Row id="folderPerGame"><Toggle on={settings.folderPerGame} label={t("set.folderPerGame")} onchange={(folderPerGame) => saveSettings({ folderPerGame })} /></Row>
  <Row id="fileName" stacked>
    <div class="name">
      <input class="field" bind:this={field} dir="ltr" value={settings.fileName} aria-label={t("set.fileName")} spellcheck="false" maxlength="120" oninput={(event) => saveSettings({ fileName: event.currentTarget.value })} />
      <div class="pieces">{#each PIECES as piece (piece)}<button onclick={() => insert(piece)}><Icon name="plus" size={13} />{t(`file.${piece}`)}</button>{/each}</div>
      {#if example}<p class="minor"><span class="dim">{t("file.example")}</span> <span dir="ltr">{settings.folderPerGame ? "Blockhaven\\" : ""}{example}.mp4</span></p>
      {:else}<p class="minor bad">{t("file.empty")}</p>{/if}
    </div>
  </Row>
</Card>
<Card>
  <Row id="storageLimit"><div style:width="150px"><Select value={settings.storageLimit} options={limits} label={t("set.storageLimit")} onchange={(storageLimit) => saveSettings({ storageLimit })} /></div></Row>
  {#if storage && settings.storageLimit && storage.clipsBytes > settings.storageLimit * 1024 ** 3}<p class="minor">{t("storage.over")}</p>{/if}
  <Row id="cache">
    <button class="btn" disabled={!storage?.cacheBytes} onclick={clear}>{t("storage.clear", { size: bytes(storage?.cacheBytes ?? 0) })}</button>
    {#if storage?.trashBytes}<button class="btn" onclick={emptyTrash}><Icon name="trash" />{t("clip.emptyTrash")}</button>{/if}
  </Row>
</Card>

<style>
  .space {
    display: grid;
    gap: 10px;
  }
  .bar {
    display: flex;
    gap: 2px;
    height: 12px;
    border-radius: 3px;
    background: var(--card);
    overflow: hidden;
  }
  .bar i {
    min-width: 2px;
  }
  .space ul {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 20px;
    font-size: 13px;
  }
  .space li {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .free {
    margin-inline-start: auto;
  }
  b {
    width: 9px;
    height: 9px;
    border-radius: 2px;
  }
  .path {
    display: flex;
    align-items: center;
    gap: 10px;
    height: var(--control);
    padding: 0 11px;
    border-radius: var(--r1);
    background: var(--stage);
    color: var(--dim);
  }
  .name {
    display: grid;
    gap: 9px;
  }
  .pieces {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .pieces button {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 27px;
    padding: 0 10px 0 7px;
    border-radius: var(--r1);
    box-shadow: inset 0 0 0 1px var(--edge);
    color: var(--dim);
    font-size: 13px;
    font-weight: 550;
  }
  .pieces button:hover {
    background: var(--raised);
    color: var(--text);
  }
</style>
