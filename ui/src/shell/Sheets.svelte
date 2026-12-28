<script lang="ts">
  import Keys from "../components/Keys.svelte";
  import Modal from "../components/Modal.svelte";
  import { t, type Key } from "../lib/i18n.svelte";
  import { commandName } from "../lib/keys";
  import { sheets } from "../lib/sheets.svelte";
  import { app } from "../lib/state.svelte";
  import AddGame from "./AddGame.svelte";
  import FitSheet from "../share/FitSheet.svelte";

  let last = sheets.open!;
  /** Stays while it closes, because buttons close it first and then need what it was about. */
  const sheet = $derived((last = sheets.open ?? last));
  const close = () => (sheets.open = null);

  let name = $state("");
  $effect(() => {
    if (sheet?.type === "name") name = sheet.value;
  });

  const command = commandName();
  /** What the open page can do, which it knows best itself. */
  const commands = app.commands?.().filter((one) => one.keys) ?? [];
  const own = [...new Set(commands.map((one) => one.group))].map((group) => [group, commands.filter((one) => one.group === group)] as const);
  const KEYS: [Key, [string, Key][]][] = [
    ["keys.everywhere", [[`${command}+KeyK`, "shell.find"], [`${command}+Digit1`, "keys.pages"], ["Alt+ArrowLeft", "shell.back"], ["?", "keys.title"]]],
    ["page.library", [["Enter", "action.open"], ["Space", "keys.choose"], [`${command}+KeyA`, "keys.chooseAll"], ["Shift+ArrowRight", "keys.reach"], ["KeyC", "keys.copyFit"], [`${command}+Shift+KeyC`, "clip.copyFile"], ["KeyF", "clip.favorite"], ["KeyE", "clip.edit"], ["F2", "clip.rename"], ["Delete", "clip.trash"], [`${command}+KeyF`, "library.search"]]],
    ["keys.player", [["Space", "player.play"], ["ArrowLeft", "keys.second"], ["Comma", "player.frameBack"], ["Period", "player.frameNext"], ["KeyI", "player.setStart"], ["KeyO", "player.setEnd"], ["KeyM", "player.addMarker"], ["ArrowUp", "mark.previous"], ["ArrowDown", "mark.next"], ["PageUp", "player.previous"], ["PageDown", "player.next"], ["Escape", "action.close"]]],
  ];
</script>

{#if sheet.type === "confirm"}
  {const question = $derived(sheet)}
  <Modal title={question.title} width={430} onclose={() => (close(), question.answer(false))}>
    <p class="dim">{question.text}</p>
    {#snippet footer()}
      <button class="btn" onclick={() => (close(), question.answer(false))}>{t("action.cancel")}</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button autofocus class={["btn", question.danger ? "danger-fill" : "main"]} onclick={() => (close(), question.answer(true))}>{question.action}</button>
    {/snippet}
  </Modal>
{:else if sheet.type === "name"}
  {const question = $derived(sheet)}
  <Modal title={question.title} width={430} onclose={() => (close(), question.answer(null))}>
    <form id="name" onsubmit={(event) => (event.preventDefault(), close(), question.answer(name))}>
      <!-- svelte-ignore a11y_autofocus -->
      <input class="field" autofocus bind:value={name} aria-label={question.label} placeholder={question.label} maxlength="120" onfocus={(event) => event.currentTarget.select()} />
    </form>
    {#snippet footer()}
      <button class="btn" onclick={() => (close(), question.answer(null))}>{t("action.cancel")}</button>
      <button class="btn main" type="submit" form="name" disabled={!name.trim()}>{t("action.save")}</button>
    {/snippet}
  </Modal>
{:else if sheet.type === "fit"}
  <FitSheet cut={sheet.cut} mb={sheet.mb} plan={sheet.plan} longest={sheet.longest} shorten={sheet.shorten} onclose={close} />
{:else if sheet.type === "game"}
  <AddGame onclose={close} />
{:else}
  <Modal title={t("keys.title")} width={760} onclose={close}>
    <div class="columns">
      {#each own as [title, commands] (title)}
        <section>
          <h3 class="label">{title}</h3>
          <dl>
            {#each commands as command (command.id)}<div><dt>{command.label}</dt><dd><Keys keys={command.keys} small /></dd></div>{/each}
          </dl>
        </section>
      {/each}
      {#each own.length ? KEYS.slice(0, 1) : KEYS as [title, keys] (title)}
        <section>
          <h3 class="label">{t(title)}</h3>
          <dl>
            {#each keys as [key, text] (key)}<div><dt>{t(text)}</dt><dd><Keys keys={key} small /></dd></div>{/each}
          </dl>
        </section>
      {/each}
    </div>
  </Modal>
{/if}

<style>
  .danger-fill {
    background: var(--bad-fill);
    color: #fff;
  }
  .danger-fill:hover {
    background: color-mix(in srgb, var(--bad-fill), white 12%);
  }
  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
    gap: 24px 32px;
  }
  dl {
    display: grid;
    gap: 7px;
    margin-top: 10px;
  }
  dl div {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 14px;
  }
</style>
