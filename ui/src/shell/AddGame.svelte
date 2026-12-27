<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import type { Commands } from "../lib/api";
  import { call, pickFiles } from "../lib/bridge";
  import { t } from "../lib/i18n.svelte";
  import { nav } from "../lib/nav.svelte";
  import { app, attempt } from "../lib/state.svelte";

  let { onclose }: { onclose: () => void } = $props();
  let programs = $state.raw<Commands["running_programs"][1] | null>(null);

  onMount(() => {
    attempt(call("running_programs")).then((found) => (programs = found ?? []));
  });
  const known = $derived(new Set(app.games.flatMap((game) => game.programs)));

  async function add(program: string, name: string) {
    const id = `exe-${program.toLowerCase().replace(/\.exe$/, "").replace(/[^a-z0-9]+/g, "-")}`;
    await attempt(call("set_game", { game: { id, name, programs: [program.toLowerCase()], custom: true, ignored: false, record: null, events: [] } }));
    onclose();
    nav.go({ page: "games", game: id });
  }

  async function browse() {
    const [path] = await pickFiles({ filters: app.platform === "windows" ? [{ name: t("game.programs"), extensions: ["exe"] }] : undefined });
    if (!path) return;
    const file = path.split(/[\\/]/).at(-1)!;
    add(file, file.replace(/\.(exe|app)$/i, ""));
  }
</script>

<Modal title={t("game.add")} width={460} {onclose}>
  <p class="dim">{t("game.addText")}</p>
  <ul>
    {#each programs ?? [] as { program, name, icon } (program)}
      <li>
        <button class="item" disabled={known.has(program.toLowerCase())} onclick={() => add(program, name)}>
          {#if icon}<img src={icon} alt="" width="20" height="20" />{:else}<Icon name="program" />{/if}
          <span class="grow cut"><strong>{name}</strong> <span class="faint minor">{program}</span></span>
          {#if known.has(program.toLowerCase())}<span class="faint minor">{t("game.known")}</span>{:else}<Icon name="plus" />{/if}
        </button>
      </li>
    {:else}
      <li class="dim">{programs ? t("game.noPrograms") : t("game.looking")}</li>
    {/each}
  </ul>
  {#snippet footer()}
    <button class="btn" onclick={browse}><Icon name="folder" />{t("game.browse")}</button>
  {/snippet}
</Modal>

<style>
  ul {
    display: grid;
    gap: 2px;
    min-height: 150px;
    margin: 14px -10px 0;
    align-content: start;
  }
  li.dim {
    padding: 8px 10px;
  }
  .item {
    height: 40px;
  }
  .item:hover {
    background: var(--raised);
  }
  .item:disabled {
    opacity: 0.6;
    pointer-events: none;
  }
  strong {
    color: var(--text);
    font-weight: 600;
  }
</style>
