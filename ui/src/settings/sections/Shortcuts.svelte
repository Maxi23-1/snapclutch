<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import Select from "../../components/Select.svelte";
  import Shortcut from "../../components/Shortcut.svelte";
  import type { Action, Gesture, Hotkey, Settings } from "../../lib/api";
  import { ACTIONS } from "../../lib/colours";
  import { t } from "../../lib/i18n.svelte";
  import { sameKeys } from "../../lib/chord";
  import { app, saveSettings } from "../../lib/state.svelte";
  import { tip } from "../../lib/tip.svelte";
  import Card from "../Card.svelte";
  import { clipLengths } from "../choices";

  let { settings }: { settings: Settings } = $props();

  const ORDER: Action[] = ["clip", "toggleRecording", "pauseRecording", "bookmark", "screenshot", "snip", "snipVideo", "toggleReplay", "toggleMic", "openWindow"];
  const GESTURES: Gesture[] = ["tap", "doubleTap", "hold"];
  const hotkeys = $derived(settings.hotkeys);
  /** With their place in the whole list, by which they are changed. */
  const of = (action: Action) => hotkeys.map((hotkey, at) => ({ hotkey, at })).filter(({ hotkey }) => hotkey.action === action);

  const save = (next: Hotkey[]) => saveSettings({ hotkeys: next });
  const change = (at: number, what: Partial<Hotkey>) => save(hotkeys.with(at, { ...hotkeys[at], ...what }));
  const add = (action: Action, keys = "") => save([...hotkeys, { action, keys, gesture: "tap", seconds: action === "clip" ? 60 : null }]);
  /** The first one of an action stays as an empty field. */
  const remove = (at: number) => save(hotkeys.filter((_, index) => index !== at));

  function clash(at: number): string | null {
    const mine = hotkeys[at];
    if (!mine.keys) return null;
    const other = hotkeys.find((one, index) => index !== at && sameKeys(one.keys, mine.keys) && one.gesture === mine.gesture);
    return other ? t(`hotkey.${other.action}`) : null;
  }
  const gestures = $derived(GESTURES.map((value) => ({ value, label: t(`gesture.${value}`) })));
</script>

<Card>
  {#each ORDER as action (action)}
    {const mine = $derived(of(action))}
    {const name = $derived(t(`hotkey.${action}`))}
    <div class="action" data-setting={action === "clip" ? "hotkeys" : undefined}>
      <span class="tile" style:--tint="var({ACTIONS[action].colour})"><Icon name={ACTIONS[action].icon} /></span>
      <div class="words">
        <h3>{name}</h3>
        <p class="dim minor">{t(`hotkey.${action}Text`)}</p>
      </div>
      <div class="side">
        <div class="keys">
          {#each mine as { hotkey, at } (at)}
            {const same = $derived(clash(at))}
            <!-- Without a key there is nothing to choose or to take away yet. -->
            {const bare = $derived(!hotkey.keys && mine.length === 1)}
            <div class={["key", { empty: bare }]}>
              <Shortcut keys={hotkey.keys} label={name} onchange={(keys) => change(at, { keys })} />
              {#if action === "clip"}<div class="length"><Select value={hotkey.seconds} options={clipLengths(hotkey.seconds)} label={t("hotkey.length")} onchange={(seconds) => change(at, { seconds })} /></div>{/if}
              {#if !bare}
                <div class="gesture"><Select value={hotkey.gesture} options={gestures} label={t("hotkey.gesture")} onchange={(gesture) => change(at, { gesture })} /></div>
                <button class="btn icon bare" aria-label="{t('action.remove')}: {name}" onclick={() => remove(at)}><Icon name="close" size={15} /></button>
              {/if}
            </div>
            {#if same}<p class="same minor"><Icon name="warning" size={14} />{t("hotkey.same", { name: same })}</p>{/if}
          {:else}
            <div class="key empty"><Shortcut keys="" label={name} onchange={(keys) => keys && add(action, keys)} /></div>
          {/each}
        </div>
        <button class="btn icon bare" disabled={!mine.some(({ hotkey }) => hotkey.keys)} aria-label={t("hotkey.addFor", { name })} {@attach tip(t("hotkey.add"))} onclick={() => add(action)}><Icon name="plus" size={16} /></button>
      </div>
    </div>
  {/each}
</Card>
<p class="dim minor">{t("set.hotkeys.about")}</p>
{#if app.platform === "linux"}<p class="dim minor">{t("hotkey.linux")}</p>{/if}

<style>
  .action {
    display: flex;
    align-items: start;
    flex-wrap: wrap;
    gap: 10px 14px;
    padding: 14px 14px 14px 20px;
  }
  .action + .action {
    border-top: 1px solid var(--line);
  }
  .words {
    flex: 1 1 140px;
  }
  .side {
    display: flex;
    gap: 14px;
  }
  .keys {
    display: grid;
    justify-items: end;
    gap: 6px;
  }
  .key {
    display: flex;
    gap: 6px;
  }
  /* In line with the fields that have a key, a gesture and a way to remove them. */
  .empty {
    margin-inline-end: calc(122px + 12px + var(--control));
  }
  .length {
    width: 128px;
  }
  .gesture {
    width: 122px;
  }
  .same {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 4px;
    color: var(--dim);
  }
</style>
