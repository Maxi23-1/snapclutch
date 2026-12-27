<script module lang="ts">
  /** Only the first visit looks for a project that was left open. After that, closing one means it. */
  let looked = false;
</script>

<script lang="ts">
  // The projects, until one is open. Then the editor itself takes over the page.
  import { onMount } from "svelte";
  import Empty from "../components/Empty.svelte";
  import Icon from "../components/Icon.svelte";
  import type { Id, ProjectInfo } from "../lib/api";
  import { openInEditor } from "../lib/actions";
  import { address, call } from "../lib/bridge";
  import { ago, clock, timeOfDay } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { openContextMenu, openMenu, type MenuItem } from "../lib/menu.svelte";
  import { nav } from "../lib/nav.svelte";
  import { confirm } from "../lib/sheets.svelte";
  import { app, attempt } from "../lib/state.svelte";

  const pages = import.meta.glob<{ default: import("svelte").Component }>("../editor/EditorPage.svelte");
  const load = Object.values(pages)[0];

  let projects = $state.raw<ProjectInfo[] | null>(null);
  const look = () => attempt(call("projects")).then((found) => (projects = found ?? []));

  onMount(async () => {
    if (!app.project && !looked) {
      looked = true;
      const open = await call("project_current").catch(() => null);
      if (open) app.project = { id: open.id, name: open.name };
    }
  });
  $effect(() => {
    if (!app.project) look();
  });

  const recent = $derived(app.clips.filter((clip) => clip.trashed === null && clip.kind !== "screenshot").slice(0, 8));

  async function open(id: Id) {
    const project = await attempt(call("project_open", { id }));
    if (project) app.project = { id: project.id, name: project.name };
  }
  async function create() {
    const project = await attempt(call("project_new", { clip: null }));
    if (project) app.project = { id: project.id, name: project.name };
  }
  async function remove(project: ProjectInfo) {
    const name = project.name || t("projects.untitled");
    if (!(await confirm({ title: t("projects.deleteTitle", { name }), text: t("projects.deleteText"), action: t("projects.delete"), danger: true }))) return;
    await attempt(call("project_delete", { id: project.id }));
    look();
  }
  const items = (project: ProjectInfo): MenuItem[] => [
    { label: t("action.open"), icon: "editor", run: () => open(project.id) },
    ...(project.clip && app.clipById.has(project.clip) ? [{ label: t("projects.showClip"), icon: "library" as const, run: () => nav.go({ page: "library", shelf: "all", clip: project.clip! }) }] : []),
    { label: t("projects.delete"), icon: "trash", danger: true, divided: true, run: () => remove(project) },
  ];
</script>

{#if app.project && load}
  {#await load() then { default: Page }}{#key app.project.id}<Page />{/key}{/await}
{:else if app.project}
  <section>
    <Empty icon="editor" title={t("projects.missing")} text={t("projects.missingText")}><button class="btn" onclick={() => (app.project = null)}>{t("projects.title")}</button></Empty>
  </section>
{:else}
  <section>
    <div class="page">
      <header>
        <h1 class="grow">{t("page.editor")}</h1>
        <button class="btn main" onclick={create}><Icon name="plus" />{t("projects.new")}</button>
      </header>

      {#if projects?.length}
        <h2>{t("projects.recent")}</h2>
        <ul class="projects">
          {#each projects as project (project.id)}
            <li>
              <button class="card" onclick={() => open(project.id)} oncontextmenu={(event) => openContextMenu(event, () => items(project))}>
                <span class="picture">
                  {#if project.thumbnail}<img src={address(project.thumbnail)} alt="" loading="lazy" />{:else}<Icon name="editor" size={30} />{/if}
                  <span class="num">{clock(project.duration)}</span>
                </span>
                <strong class="cut" dir="auto">{project.name || t("projects.untitled")}</strong>
                <small class="dim">{t("projects.changed", { when: ago(project.changed) })}</small>
              </button>
              <button class="btn icon bare more" aria-label={t("action.more")} onclick={(event) => openMenu(event, () => items(project), { end: true })}><Icon name="more" /></button>
            </li>
          {/each}
        </ul>
      {:else if projects}
        <Empty icon="editor" title={t("projects.empty")} text={t("projects.emptyText")} />
      {/if}

      {#if projects && recent.length}
        <h2>{t("projects.fromClip")}</h2>
        <ul class="clips">
          {#each recent as clip (clip.id)}
            <li>
              <button class="card" onclick={() => openInEditor(clip)}>
                <span class="picture"><img src={address(`clip-thumb/${clip.id}`)} alt="" loading="lazy" /><span class="num">{clock(clip.duration)}</span></span>
                <strong class="cut" dir="auto">{clip.title}</strong>
                <small class="dim">{timeOfDay(clip.created)}</small>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </section>
{/if}

<style>
  section {
    flex: 1;
    min-width: 0;
    background: var(--stage);
    border-start-start-radius: var(--r3);
    overflow-y: auto;
  }
  .page {
    max-width: 1240px;
    margin: 0 auto;
    padding: 30px 32px 48px;
    animation: appear var(--quick);
  }
  header {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  h2 {
    margin: 28px 0 12px;
  }
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 20px 16px;
  }
  .clips {
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
  }
  li {
    position: relative;
    min-width: 0;
  }
  .card {
    display: block;
    width: 100%;
    padding-bottom: 11px;
    border-radius: var(--r2);
    background: var(--card);
    overflow: hidden;
    transition: background var(--quick);
  }
  .card:hover {
    background: var(--raised);
  }
  .card > :is(strong, small) {
    padding-inline: 12px;
  }
  .picture {
    position: relative;
    display: grid;
    place-items: center;
    aspect-ratio: 16 / 9;
    margin-bottom: 9px;
    background: color-mix(in srgb, var(--export) 14%, var(--card));
    color: var(--export);
    overflow: hidden;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .picture .num {
    position: absolute;
    inset-inline-end: 8px;
    bottom: 8px;
    padding: 1px 6px;
    border-radius: calc(var(--round) * 8px);
    background: rgb(8 9 10 / 0.78);
    color: #fff;
    font-size: 12.5px;
    font-weight: 620;
  }
  strong,
  small {
    display: block;
  }
  strong {
    font-weight: 620;
  }
  .more {
    position: absolute;
    inset-inline-end: 7px;
    bottom: 13px;
    opacity: 0;
  }
  li:hover .more,
  .more:focus-visible {
    opacity: 1;
  }
  .projects .card strong {
    padding-inline-end: 44px;
  }
</style>
