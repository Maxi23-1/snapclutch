<script lang="ts">
  // Ready-made texts. A picture of each is drawn by the code that draws them in the video.
  import Icon from "../../components/Icon.svelte";
  import type { TextContent } from "../../lib/api";
  import { t } from "../../lib/i18n.svelte";
  import { carry } from "../carry";
  import { addText } from "../commands";
  import { editor } from "../editor.svelte";
  import { ready } from "../fonts";
  import { animate } from "../frames";
  import { STYLES, drawText, layout, newText, restsAfter, type TextStyle } from "../text";
  import type { Landing } from "../ui.svelte";
  import Panel from "./Panel.svelte";

  const textOf = (style: TextStyle) => t(`editor.style.${style.id}` as "editor.style.title");
  const contentOf = (style: TextStyle): TextContent => newText({ ...style.content, text: textOf(style) });

  /** Draws the text, and moves it while the pointer is there. */
  const show = (style: TextStyle) => (node: HTMLCanvasElement) => {
    const [width, height] = [node.clientWidth, node.clientHeight];
    const scale = Math.min(2, devicePixelRatio);
    [node.width, node.height] = [width * scale, height * scale];
    const pen = node.getContext("2d")!;
    const content = contentOf(style);
    const paper = new OffscreenCanvas(1, 1);
    let since: number | null = null;
    let halt = () => {};
    const draw = () => {
      // As large as fits, because a caption is small on a video but not on its card.
      let made = layout(content, { width: 4000, height: 1000 }, 0.2);
      const fits = Math.min((node.width * 0.84) / made.block.width, (node.height * 0.62) / made.block.height);
      made = layout(content, { width: 4000, height: 1000 }, 0.2 * fits);
      [paper.width, paper.height] = [made.width, made.height];
      const rests = restsAfter(content);
      const seconds = since === null ? (rests === Infinity ? 0 : rests) : ((performance.now() - since) / 1000) % (rests === Infinity ? 1e4 : rests + 0.9);
      drawText(paper.getContext("2d")!, made, seconds);
      pen.clearRect(0, 0, node.width, node.height);
      pen.drawImage(paper, (node.width - made.width) / 2, (node.height - made.height) / 2);
      return since !== null;
    };
    if (ready(content.font, () => node.isConnected && draw())) draw();
    const card = node.closest<HTMLElement>(".card")!;
    const enter = () => {
      if (!content.animation) return;
      since = performance.now();
      halt = animate(draw);
    };
    const leave = () => {
      halt();
      since = null;
      draw();
    };
    card.addEventListener("pointerenter", enter);
    card.addEventListener("pointerleave", leave);
    return () => halt();
  };

  function add(style: TextStyle, at?: Landing) {
    const content = contentOf(style);
    if (!at) return addText(content, style);
    const { x = 0.5, y = 0.5 } = style;
    editor.addDrawn(content, { x: { value: x, keys: [] }, y: { value: y, keys: [] } }, { at: at.at, track: at.track });
  }
  const drawn = (type: "solid" | "adjust", at?: Landing) => editor.addDrawn(type === "solid" ? { type, color: "#2b2f36" } : { type }, {}, at ? { at: at.at, track: at.track } : {});
</script>

<Panel>
  <ul class="cards">
    {#each STYLES as style (style.id)}
      <li>
        <button class="card" aria-label={t("editor.addNamed", { name: textOf(style) })} onpointerdown={(event) => carry(event, { title: textOf(style), picture: null, duration: 3, as: "picture" }, (at) => add(style, at), () => add(style))} onkeydown={(event) => (event.key === "Enter" || event.key === " ") && add(style)}>
          <span class="shot"><canvas {@attach show(style)}></canvas></span>
        </button>
      </li>
    {/each}
  </ul>
  <h3>{t("editor.layers")}</h3>
  <button class="item" onpointerdown={(event) => carry(event, { title: t("editor.colour"), picture: null, duration: 5, as: "picture" }, (at) => drawn("solid", at), () => drawn("solid"))} onkeydown={(event) => (event.key === "Enter" || event.key === " ") && drawn("solid")}><Icon name="palette" /><span class="grow">{t("editor.colourLayer")}</span></button>
  <button class="item" onpointerdown={(event) => carry(event, { title: t("editor.adjust"), picture: null, duration: 5, as: "picture" }, (at) => drawn("adjust", at), () => drawn("adjust"))} onkeydown={(event) => (event.key === "Enter" || event.key === " ") && drawn("adjust")}><Icon name="layer" /><span class="grow">{t("editor.adjustLayer")}</span></button>
  <p class="faint minor">{t("editor.adjustAbout")}</p>
</Panel>

<style>
  .cards {
    gap: 8px !important;
  }
  .shot {
    margin: 0 !important;
    aspect-ratio: 16 / 10 !important;
    background: #34383d !important;
  }
  .item:hover {
    background: var(--raised);
  }
  p {
    padding: 4px 10px;
  }
</style>
