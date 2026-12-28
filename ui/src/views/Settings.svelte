<script lang="ts">
  import type { Component } from "svelte";
  import Icon from "../components/Icon.svelte";
  import type { Settings } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { searchKey } from "../lib/keys";
  import { nav } from "../lib/nav.svelte";
  import { app } from "../lib/state.svelte";
  import { SECTIONS, searchSettings, type Group, type Section } from "../settings/index";
  import About from "../settings/sections/About.svelte";
  import Appearance from "../settings/sections/Appearance.svelte";
  import Notices from "../settings/sections/Notices.svelte";
  import Quality from "../settings/sections/Quality.svelte";
  import Recording from "../settings/sections/Recording.svelte";
  import Screenshots from "../settings/sections/Screenshots.svelte";
  import Sharing from "../settings/sections/Sharing.svelte";
  import Shortcuts from "../settings/sections/Shortcuts.svelte";
  import Sound from "../settings/sections/Sound.svelte";
  import StoragePage from "../settings/sections/Storage.svelte";
  import System from "../settings/sections/System.svelte";
  import Voice from "../settings/sections/Voice.svelte";

  const PAGES: Record<Section, Component<{ settings: Settings }>> = {
    recording: Recording, quality: Quality, sound: Sound, screenshots: Screenshots, shortcuts: Shortcuts, voice: Voice, notices: Notices,
    storage: StoragePage, sharing: Sharing, appearance: Appearance, system: System, about: About,
  };
  const GROUPS: Group[] = ["record", "clips", "app"];

  let query = $state("");
  const section = $derived((nav.now.section ?? "recording") as Section);
  const Content = $derived(PAGES[section] ?? Recording);
  const hits = $derived(query.trim() ? searchSettings(query) : null);

  function open(section: Section, setting?: string) {
    const route = { page: "settings" as const, section, setting };
    // Looking through the results is one step, not many.
    if (nav.now.setting && setting) nav.replace(route);
    else nav.go(route);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && query) {
      event.stopPropagation();
      query = "";
    }
    if (event.key === "Enter" && hits?.length) open(hits[0].section, hits[0].id);
  }
</script>

<aside>
  <label class="search"><Icon name="search" size={16} /><input type="search" bind:value={query} {onkeydown} placeholder={t("settings.search")} aria-label={t("settings.search")} spellcheck="false" {@attach searchKey} /></label>
  <nav aria-label={t("page.settings")}>
    {#if hits}
      <ul>
        {#each hits as { id, section: where } (id)}
          <li>
            <button class="item hit" aria-current={nav.now.setting === id ? "true" : undefined} onclick={() => open(where, id)}>
              <span class="grow"><span class="cut">{t(`set.${id}`)}</span><small class="faint cut">{t(`section.${where}`)}</small></span>
            </button>
          </li>
        {:else}<li class="none dim minor">{t("settings.nothing")}</li>{/each}
      </ul>
    {:else}
      {#each GROUPS as group (group)}
        <h3 class="label">{t(`group.${group}`)}</h3>
        <ul>
          {#each SECTIONS.filter((one) => one.group === group) as { id, icon } (id)}
            <li><button class="item" aria-current={id === section ? "page" : undefined} aria-label={t(`section.${id}`)} onclick={() => open(id)}><Icon name={icon} /><span class="grow cut">{t(`section.${id}`)}</span></button></li>
          {/each}
        </ul>
      {/each}
    {/if}
  </nav>
</aside>

<section>
  {#key section}
    <div class="scroll">
      <div class="page">
        <header>
          <span class="tile"><Icon name={SECTIONS.find((one) => one.id === section)?.icon ?? "settings"} size={24} /></span>
          <div>
            <h1>{t(`section.${section}`)}</h1>
            <p class="dim">{t(`section.${section}.about`)}</p>
          </div>
        </header>
        <!-- Made anew for another setting, so that a second search result is pointed at too. -->
        {#key nav.now.setting}<Content settings={app.settings} />{/key}
      </div>
    </div>
  {/key}
</section>

<style>
  aside {
    display: flex;
    flex-direction: column;
    flex: none;
    width: 250px;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
    height: var(--control);
    margin: 10px 12px 6px 6px;
    padding: 0 10px;
    border-radius: var(--r1);
    background: var(--card);
    color: var(--faint);
  }
  .search:focus-within {
    outline: 2px solid var(--accent-line);
    outline-offset: -2px;
  }
  input {
    flex: 1;
    width: 0;
    border: 0;
    padding: 0;
    background: none;
    outline: none;
    color: var(--text);
    user-select: text;
    -webkit-user-select: text;
  }
  nav {
    flex: 1;
    min-height: 0;
    padding: 0 12px 16px 4px;
    overflow-y: auto;
  }
  .label {
    padding: 14px 10px 5px;
  }
  li {
    margin-bottom: 1px;
  }
  .hit {
    height: 48px;
  }
  .hit .grow {
    display: grid;
  }
  small {
    font-size: 12.5px;
    font-weight: 400;
  }
  .none {
    padding: 10px;
  }
  section {
    flex: 1;
    min-width: 0;
    background: var(--stage);
    border-start-start-radius: var(--r3);
    overflow: hidden;
  }
  .scroll {
    height: 100%;
    overflow-y: auto;
    scrollbar-gutter: stable;
  }
  .page {
    display: grid;
    gap: 26px;
    max-width: 816px;
    margin: 0 auto;
    padding: 34px 28px 56px;
    animation: appear var(--quick);
  }
  header {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  header .tile {
    width: 50px;
    height: 50px;
    border-radius: var(--r2);
  }
  header p {
    margin-top: 4px;
  }
  @media (max-width: 860px) {
    aside {
      width: 60px;
    }
    aside:focus-within:has(input:focus),
    aside:has(.hit) {
      width: 236px;
    }
    aside:not(:has(.hit)):not(:has(input:focus)) :is(.label, .item span) {
      display: none;
    }
    .search {
      margin-inline: 4px 10px;
      padding: 0 12px;
    }
    .page {
      padding: 22px 18px 40px;
    }
  }
</style>
