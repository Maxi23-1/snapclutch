<script lang="ts">
  import { untrack } from "svelte";
  // What is being recorded right now, and everything about it one click away.
  import GameIcon from "../components/GameIcon.svelte";
  import Icon from "../components/Icon.svelte";
  import Popover from "../components/Popover.svelte";
  import Ticks from "../components/Ticks.svelte";
  import Toggle from "../components/Toggle.svelte";
  import { muteMic, setReplay, takeScreenshot } from "../lib/actions";
  import { bytes, clock, codecName, encoderName, span } from "../lib/format";
  import { number, t } from "../lib/i18n.svelte";
  import { nav } from "../lib/nav.svelte";
  import { app, describe } from "../lib/state.svelte";
  import { tintOf } from "../lib/tint.svelte";

  let button = $state<HTMLElement | null>(null);
  let open = $state(false);

  const now = $derived(app.recording);
  const stats = $derived(now.stats);
  const length = $derived((now.game && app.gameById.get(now.game.id)?.record?.replaySeconds) || app.settings.record.replaySeconds);
  const buffered = $derived(Math.min(length, stats?.buffered ?? 0));
  const recording = $derived(stats?.recording != null);
  /** Now and then a light runs along the ruler, only when the recorder has just told that it is still at it. */
  let sweep = $state(0);
  let swept = 0;
  $effect(() => {
    if (!stats || !now.active || performance.now() - swept < 3500) return;
    swept = performance.now();
    untrack(() => sweep++);
  });
  /** A part of the screen, which no game has anything to do with. */
  const region = $derived(recording && now.target === "region");
  /** What counts is the recording that was started by hand, and not how far back the replay reaches. */
  const alone = $derived(recording && (region || !now.active));
  const mood = $derived(now.problem ? "problem" : now.active || recording ? "on" : !now.on || now.game || app.settings.mode === "manual" ? "off" : "waiting");
  /** What goes wrong while it records all the same. */
  const troubles = $derived([
    ...(now.silent.includes("mic") ? [t("status.micSilent")] : []),
    ...(now.silent.includes("sound") ? [t("status.soundSilent")] : []),
    ...(now.elsewhere ? [t("status.elsewhere")] : []),
    ...(now.keysBlocked ? [t("status.keysBlocked")] : []),
  ]);
  const title = $derived(region ? t("status.region") : (now.active || recording) && now.target === "screen" ? t("status.screen") : (now.game?.name ?? t(mood === "waiting" ? "status.waiting" : app.settings.mode === "manual" ? "status.byHand" : "status.noGame")));
  const line = $derived(
    mood === "problem" ? t("status.problem") : alone ? `${t(stats?.paused ? "status.paused" : "status.recording")} ${clock(stats?.recording ?? 0)}` : mood === "on" ? t("status.ready", { time: clock(buffered) }) : mood === "off" ? t(app.settings.mode === "manual" ? "status.byHandText" : "status.off") : t("status.waitingText"),
  );
</script>

<button class={["status", mood]} style={tintOf(region ? undefined : now.game?.id)} bind:this={button} data-tour="status" aria-expanded={open} aria-label={[title, line, ...troubles].join(". ")} onclick={() => (open = !open)}>
  {#if region}<span class="sign region"><Icon name="snipVideo" /></span>
  {:else if now.game}<GameIcon id={now.game.id} size={30} />
  {:else}<span class="sign"><Icon name={now.target === "screen" ? "system" : "games"} /></span>{/if}
  <span class="words">
    <strong class="cut">{title}</strong>
    {#if mood === "on" && !alone}
      <span class="gauge"><span><Ticks value={buffered / length} height={8} colour={recording ? "--recording" : undefined} {sweep} alive /></span><small class="num">{clock(buffered)}</small></span>
    {:else}
      <small>{#if mood === "problem"}<Icon name="warning" size={13} />{/if}<span class="cut">{line}</span></small>
    {/if}
  </span>
  {#if troubles.length && mood !== "problem"}<span class="hint"><Icon name="warning" size={15} /></span>{/if}
</button>

{#if open && button}
  <Popover anchor={button} label={title} width={330} onclose={() => (open = false)}>
    <div class="about">
      {#if now.problem}<p class="trouble"><Icon name="warning" />{describe(now.problem)}</p>{/if}
      {#each troubles as trouble (trouble)}<p class="trouble mild"><Icon name="warning" />{trouble}</p>{/each}
      <div class="line">
        <span class="grow"><strong>{t("status.replay")}</strong><small class="dim">{now.active ? t("status.replayOn", { length: span(length) }) : t("status.replayOff")}</small></span>
        <Toggle on={now.active} label={t("status.replay")} onchange={setReplay} />
      </div>
      <div class="line">
        <span class="grow"><strong>{t("status.mic")}</strong>{#if now.micMuted}<small class="dim">{t("status.micOff")}</small>{:else if !now.silent.includes("mic")}<small class="dim">{t("status.micOn")}</small>{/if}</span>
        <Toggle on={!now.micMuted} label={t("status.mic")} onchange={(on) => muteMic(!on)} />
      </div>
      {#if stats}
        <dl class="num">
          <div><dt>{t("status.picture")}</dt><dd>{stats.height}p · {number(stats.fps)} fps</dd></div>
          <div><dt>{t("status.encoder")}</dt><dd>{codecName(stats.codec)}{stats.encoder ? ` · ${encoderName(stats.encoder)}` : ""}</dd></div>
          <div><dt>{t("status.memory")}</dt><dd>{bytes(stats.memoryBytes)}{stats.diskBytes ? ` + ${t("status.onDisk", { size: bytes(stats.diskBytes) })}` : ""}</dd></div>
          <div><dt>{t("status.dropped")}</dt><dd>{number(stats.dropped)}</dd></div>
        </dl>
      {/if}
      <div class="row">
        <button class="btn grow" onclick={takeScreenshot}><Icon name="screenshot" />{t("shell.screenshot")}</button>
        <button class="btn icon" aria-label={t("status.settings")} onclick={() => ((open = false), nav.go({ page: "settings", section: "recording" }))}><Icon name="settings" /></button>
      </div>
    </div>
  </Popover>
{/if}

<style>
  .status {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: 0 1 auto;
    min-width: 0;
    height: 42px;
    padding-inline: 6px 12px;
    border-radius: var(--r2);
    background: color-mix(in srgb, var(--tint, var(--chrome)) 17%, var(--chrome));
    transition: background var(--quick);
  }
  .status:hover,
  .status[aria-expanded="true"] {
    background: color-mix(in srgb, var(--tint, var(--text)) 26%, var(--chrome));
  }
  .sign {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    flex: none;
    border-radius: var(--r1);
    background: var(--raised);
    color: var(--faint);
  }
  .region {
    background: color-mix(in srgb, var(--recording) 20%, var(--raised));
    color: var(--recording);
  }
  .words {
    display: grid;
    gap: 1px;
    min-width: 0;
    max-width: 220px;
    line-height: 1.2;
  }
  strong {
    font-weight: 650;
  }
  small {
    font-size: 12.5px;
    color: var(--dim);
  }
  .words small {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .problem small {
    color: var(--bad);
  }
  .gauge {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .gauge > span {
    width: 92px;
  }
  .about {
    display: grid;
    gap: 14px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .line small {
    display: block;
  }
  dl {
    display: grid;
    gap: 5px;
    padding: 12px 0;
    border-block: 1px solid var(--line);
    font-size: 13px;
  }
  dl div {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  dt {
    color: var(--dim);
  }
  .trouble {
    display: flex;
    gap: 9px;
    color: var(--bad);
  }
  .hint {
    display: grid;
    color: var(--dim);
  }
  .mild {
    color: var(--dim);
  }
  @media (max-width: 860px) {
    .words {
      max-width: 130px;
    }
    .gauge > span {
      width: 60px;
    }
  }
</style>
