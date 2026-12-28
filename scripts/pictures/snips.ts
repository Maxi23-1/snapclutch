// The snipping tool is drawn by `crates/snip` and not by a page, so its pictures come from a test of that crate, which
// draws it over a desktop that is painted here. No window opens. Only on Windows:
//
//   node scripts/pictures/snips.ts

import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Edge } from "./edge.ts";
import { serve } from "./serve.ts";

const ROOT = join(import.meta.dirname, "../..");
const OUT = process.env.OUT ?? join(ROOT, "docs/images");
const WORK = join(ROOT, "scratch/pictures");
/** As `invented` in `crates/snip/src/windows/screen.rs`. */
const [WIDTH, HEIGHT] = [1280, 720];

mkdirSync(OUT, { recursive: true });
mkdirSync(WORK, { recursive: true });
const server = await serve(5298);
const edge = await Edge.start(join(WORK, "profile"));
try {
  const page = await edge.page(WIDTH, HEIGHT, 1);
  // A game in a window, at the place where the test of the crate has one.
  const GAME = `img[src*="clip-thumb/c6"]`;
  await page.open(server.address);
  await page.until(`document.querySelector('${GAME}')?.naturalWidth && !window.painting.size`, "the picture of a game", 120_000);
  const pixels = await page.run<string>(`
    const canvas = Object.assign(document.createElement("canvas"), { width: ${WIDTH}, height: ${HEIGHT} });
    const pen = canvas.getContext("2d");
    const sky = pen.createLinearGradient(0, 0, ${WIDTH}, ${HEIGHT});
    for (const [at, colour] of [[0, "#17324d"], [0.5, "#3c6e8f"], [1, "#e9a35b"]]) sky.addColorStop(at, colour);
    pen.fillStyle = sky;
    pen.fillRect(0, 0, ${WIDTH}, ${HEIGHT});
    const image = document.querySelector('${GAME}');
    pen.shadowColor = "#0009";
    pen.shadowBlur = 40;
    pen.fillStyle = "#1b1d21";
    pen.fillRect(200, 200, 800, 400);
    pen.shadowBlur = 0;
    const tall = image.width * 368 / 800;
    pen.drawImage(image, 0, (image.height - tall) / 2, image.width, tall, 200, 232, 800, 368);
    pen.fillStyle = "#e8e8ea";
    pen.font = "600 13px Segoe UI";
    pen.fillText("A Skyward Tale", 214, 221);
    const { data } = pen.getImageData(0, 0, ${WIDTH}, ${HEIGHT});
    for (let i = 0; i < data.length; i += 4) [data[i], data[i + 2]] = [data[i + 2], data[i]];
    let text = "";
    for (let i = 0; i < data.length; i += 32768) text += String.fromCharCode(...data.subarray(i, i + 32768));
    return btoa(text);`);
  const desktop = join(WORK, "desktop.bgra");
  writeFileSync(desktop, Buffer.from(pixels, "base64"));

  const { status } = spawnSync("bash", ["scripts/cargo.sh", "test", "-p", "snapclutch-snip", "looks", "--", "--ignored"], { cwd: ROOT, stdio: "inherit", env: { ...process.env, SNAPCLUTCH_DESKTOP: desktop } });
  if (status) throw new Error("the test that draws the snipping tool did not work");

  // The small ones have round corners, which are black in the files. They get a piece of the desktop behind them.
  for (const [from, name, small] of [["open", "snip", false], ["drag", "snip-drag", false], ["card", "snip-card", true], ["bar", "snip-bar", true]] as const) {
    const png = readFileSync(join(tmpdir(), "snapclutch-looks", `${from}.png`)).toString("base64");
    const webp = await page.run<string>(`
      const image = new Image();
      image.src = "data:image/png;base64,${png}";
      await image.decode();
      const paper = new OffscreenCanvas(image.width, image.height).getContext("2d");
      paper.drawImage(image, 0, 0);
      let wide = image.width;
      if (${small}) {
        const drawn = paper.getImageData(0, 0, image.width, image.height);
        const isEmpty = (at) => !drawn.data[at] && !drawn.data[at + 1] && !drawn.data[at + 2];
        while (isEmpty(((image.height >> 1) * image.width + wide - 1) * 4)) wide--;
        for (let y = 0; y < image.height; y++) for (let x = 0; x < image.width; x++) {
          const isCorner = (x < 24 || x > wide - 24) && (y < 24 || y > image.height - 24);
          const at = (y * image.width + x) * 4;
          if (isEmpty(at) && (isCorner || x >= wide)) drawn.data[at + 3] = 0;
        }
        paper.putImageData(drawn, 0, 0);
      }
      const edge = ${small} ? 28 : 0;
      const canvas = Object.assign(document.createElement("canvas"), { width: wide + edge * 2, height: image.height + edge * 2 });
      const pen = canvas.getContext("2d");
      const sky = pen.createLinearGradient(0, 0, canvas.width, canvas.height);
      for (const [at, colour] of [[0, "#3c6e8f"], [1, "#e9a35b"]]) sky.addColorStop(at, colour);
      pen.fillStyle = sky;
      pen.fillRect(0, 0, canvas.width, canvas.height);
      pen.drawImage(paper.canvas, edge, edge);
      return canvas.toDataURL("image/webp", 0.88).split(",")[1];`);
    writeFileSync(join(OUT, `${name}.webp`), Buffer.from(webp, "base64"));
  }
} finally {
  await edge.close();
  await server.close();
}
// Vite would keep the program alive.
process.exit();
