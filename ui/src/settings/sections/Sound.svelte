<script lang="ts">
  import { onMount } from "svelte";
  import Select from "../../components/Select.svelte";
  import Slider from "../../components/Slider.svelte";
  import Ticks from "../../components/Ticks.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import type { AudioRole, AudioTrackConfig, Commands, Settings } from "../../lib/api";
  import { call } from "../../lib/bridge";
  import { TRACKS } from "../../lib/colours";
  import { percent } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { app, saveRecord } from "../../lib/state.svelte";
  import Card from "../Card.svelte";
  import { differs } from "../choices";
  import Row from "../Row.svelte";

  let { settings }: { settings: Settings } = $props();

  const EMPTY: AudioTrackConfig = { role: "app", enabled: false, volume: 1, device: null, program: null, mono: false };
  const ROLES: [AudioRole, "trackGame" | "trackMic" | "trackSystem" | "trackApp"][] = [["game", "trackGame"], ["mic", "trackMic"], ["system", "trackSystem"], ["app", "trackApp"]];

  let devices = $state.raw<Commands["audio_devices"][1]>({ inputs: [], programs: [] });
  onMount(() => {
    call("audio_devices").then((found) => (devices = found)).catch(() => {});
    call("watch_levels", { on: true }).catch(() => {});
    return () => call("watch_levels", { on: false }).catch(() => {});
  });

  const audio = $derived(settings.record.audio);
  const trackOf = (role: AudioRole) => audio.find((track) => track.role === role) ?? { ...EMPTY, role };
  const mic = $derived(trackOf("mic"));
  const games = $derived(app.games.filter((game) => differs(game.record, settings.record, ["audio"])));
  const roles = $derived(ROLES.filter(([role]) => !(role === "app" && app.missing.includes("appAudio")) && !(role === "game" && app.missing.includes("gameAudio"))));

  function change(role: AudioRole, what: Partial<AudioTrackConfig>) {
    const next = { ...trackOf(role), ...what };
    saveRecord({ audio: audio.some((track) => track.role === role) ? audio.map((track) => (track.role === role ? next : track)) : [...audio, next] });
  }

  const microphones = $derived([{ value: null as string | null, label: t("sound.defaultMic") }, ...devices.inputs.map((input) => ({ value: input.id, label: input.name }))]);
  const programs = $derived.by(() => {
    const chosen = trackOf("app").program;
    const list = devices.programs.map((one) => ({ value: one.program as string | null, label: one.name }));
    return chosen && !list.some((one) => one.value === chosen) ? [{ value: chosen, label: chosen }, ...list] : list;
  });
</script>

<Card>
  {#each roles as [role, id], at (role)}
    {const track = $derived(trackOf(role))}
    {const name = $derived(t(`set.${id}`))}
    <Row {id} sign={TRACKS[role]} games={at === 0 ? games : []}>
      <Toggle on={track.enabled} label={name} onchange={(enabled) => change(role, { enabled })} />
      {#snippet below()}
        {#if track.enabled}
          <div class="mix">
            {#if role === "app"}<div class="program"><Select value={track.program} options={programs} label={t("sound.chooseProgram")} onchange={(program) => change("app", { program })} />{#if !track.program}<span class="faint minor">{t("sound.chooseProgram")}</span>{/if}</div>{/if}
            <div class="level"><Ticks value={Math.min(1, (app.levels[role] ?? 0) * track.volume)} colour={(app.levels[role] ?? 0) * track.volume > 0.97 ? "--recording" : TRACKS[role].colour} height={10} label={t("sound.level", { name })} /></div>
            <div class="volume"><Slider value={track.volume} colour={TRACKS[role].colour} max={2} step={0.05} reset={1} label={t("sound.volume", { name })} text={percent(track.volume)} oninput={(volume) => change(role, { volume })} /></div>
            <span class="num minor dim value">{percent(track.volume)}</span>
          </div>
        {/if}
      {/snippet}
    </Row>
  {/each}
</Card>
<Card>
  <Row id="micDevice"><div style:width="280px"><Select value={mic.device} options={microphones} label={t("set.micDevice")} onchange={(device) => change("mic", { device })} /></div></Row>
  <Row id="micMono"><Toggle on={mic.mono} label={t("set.micMono")} onchange={(mono) => change("mic", { mono })} /></Row>
</Card>

<style>
  .mix {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px 18px;
  }
  .program {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-basis: 100%;
  }
  .program > :global(button) {
    width: 220px;
  }
  .level {
    flex: 1 1 160px;
  }
  .volume {
    width: 170px;
  }
  .value {
    width: 40px;
    text-align: end;
  }
</style>
