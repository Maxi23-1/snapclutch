// Edge without a window, driven over its own protocol, so that no package is needed for it.

import { spawn, type ChildProcess } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";

const PLACES = [
  process.env.BROWSER,
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
  "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
  "/usr/bin/microsoft-edge",
  "/usr/bin/chromium",
];
export const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));

type Answer = { id?: number; sessionId?: string; method?: string; params?: any; result?: any; error?: { message: string } };

export class Edge {
  private next = 1;
  private waiting = new Map<number, { done: (value: any) => void; fail: (error: Error) => void }>();
  pages = new Map<string, Page>();
  private socket: WebSocket;
  private child: ChildProcess;

  private constructor(socket: WebSocket, child: ChildProcess) {
    [this.socket, this.child] = [socket, child];
    socket.onmessage = ({ data }) => {
      const answer: Answer = JSON.parse(String(data));
      if (answer.id === undefined) return this.pages.get(answer.sessionId ?? "")?.heard(answer.method!, answer.params);
      const asked = this.waiting.get(answer.id);
      this.waiting.delete(answer.id);
      if (answer.error) asked?.fail(new Error(answer.error.message));
      else asked?.done(answer.result);
    };
  }

  /** `profile` is kept, because it holds the compiled shaders, which take most of the time. */
  static async start(profile: string): Promise<Edge> {
    const program = PLACES.find((path) => path && existsSync(path));
    if (!program) throw new Error("no Edge or Chromium here. Set BROWSER to its program.");
    const file = join(profile, "DevToolsActivePort");
    mkdirSync(profile, { recursive: true });
    rmSync(file, { force: true });
    const child = spawn(
      program,
      ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--mute-audio", "--no-first-run", "--disable-extensions", "--disable-background-networking", "--disable-sync", "--hide-scrollbars", "--force-color-profile=srgb", "--lang=en-US", "--autoplay-policy=no-user-gesture-required", "about:blank"],
      { stdio: "ignore", windowsHide: true },
    );
    for (let i = 0; i < 100 && !existsSync(file); i++) await wait(100);
    await wait(100);
    const [port, path] = readFileSync(file, "utf8").trim().split("\n");
    const socket = new WebSocket(`ws://127.0.0.1:${port}${path}`);
    await new Promise((done, fail) => ((socket.onopen = done), (socket.onerror = fail)));
    return new Edge(socket, child);
  }

  send(method: string, params: object = {}, sessionId?: string): Promise<any> {
    const id = this.next++;
    this.socket.send(JSON.stringify({ id, method, params, sessionId }));
    return new Promise((done, fail) => this.waiting.set(id, { done, fail }));
  }

  async page(width: number, height: number, sharp: number): Promise<Page> {
    const { targetId } = await this.send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await this.send("Target.attachToTarget", { targetId, flatten: true });
    const page = new Page(this, sessionId, targetId);
    this.pages.set(sessionId, page);
    await page.send("Page.enable");
    await page.send("Runtime.enable");
    await page.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: sharp, mobile: false });
    // Otherwise a page nobody looks at gets no focus rings, no carets and slow timers.
    await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
    // The same evening wherever and whenever the pictures are made.
    await page.send("Emulation.setTimezoneOverride", { timezoneId: "UTC" });
    await page.send("Emulation.setLocaleOverride", { locale: "en-US" });
    await page.send("Page.addScriptToEvaluateOnNewDocument", {
      // The page would remember what an earlier picture had open. The profile is only kept for the shaders.
      source: `{ const kept = new Map(); Object.defineProperty(window, "localStorage", { value: { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => void kept.set(key, String(value)), removeItem: (key) => void kept.delete(key), clear: () => kept.clear() } }); }
        { const late = ${Date.UTC(2026, 11, 27, 21, 42)} - Date.now(), Real = Date;
        globalThis.Date = class extends Real { constructor(...all) { super(...(all.length ? all : [Real.now() + late])); } static now() { return Real.now() + late; } }; }`,
    });
    return page;
  }

  async close() {
    await Promise.race([this.send("Browser.close").catch(() => {}), wait(2000)]);
    await Promise.race([new Promise((done) => (this.child.exitCode === null ? this.child.once("exit", done) : done(0))), wait(4000)]);
    this.child.kill();
  }
}

const NUMBERS: Record<string, number> = { Enter: 13, Escape: 27, Space: 32, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Delete: 46, Home: 36, End: 35, F2: 113, F8: 119 };

export class Page {
  /** What went wrong on the page. */
  trouble: string[] = [];
  private edge: Edge;
  private session: string;
  private target: string;
  constructor(edge: Edge, session: string, target: string) {
    [this.edge, this.session, this.target] = [edge, session, target];
  }

  heard(method: string, params: any) {
    if (method === "Runtime.exceptionThrown") this.trouble.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    if (method === "Runtime.consoleAPICalled" && params.type === "error") this.trouble.push(params.args.map((one: any) => one.value ?? one.description).join(" "));
  }
  /** This page and the ones next to it. */
  all = () => [...this.edge.pages.values()];
  send = (method: string, params: object = {}) => this.edge.send(method, params, this.session);

  async run<T = unknown>(code: string): Promise<T> {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", { expression: `(async () => { ${code} })()`, awaitPromise: true, returnByValue: true, userGesture: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  }
  async until(code: string, what = code, ms = 30_000) {
    for (const end = Date.now() + ms; Date.now() < end; await wait(60)) if (await this.run(`return !!(${code})`).catch(() => false)) return;
    throw new Error(`waited in vain for ${what}`);
  }
  async open(url: string) {
    await this.send("Page.navigate", { url });
    await this.until(`document.readyState === "complete" && document.querySelector(".app, .welcome, [data-ready]")`, url, 60_000);
  }

  /** The middle of the first thing that fits: a selector, or `=text` for a button or an entry with that text. */
  async find(what: string, at = [0.5, 0.5]): Promise<[number, number]> {
    const look = what.startsWith("=")
      ? `[...document.querySelectorAll("button, [role=menuitem], [role=menuitemcheckbox], [role=radio], a, label")].filter((e) => e.offsetParent && (e.textContent.trim() === text || e.getAttribute("aria-label") === text))[0] ?? [...document.querySelectorAll("button, [role=menuitem], [role=radio]")].filter((e) => e.offsetParent && e.textContent.includes(text))[0]`
      : `document.querySelector(text)`;
    const text = JSON.stringify(what.startsWith("=") ? what.slice(1) : what);
    await this.until(`(() => { const text = ${text}; return ${look}; })()`, what, 15_000);
    return this.run(`const text = ${text}; const e = ${look}; e.scrollIntoView({ block: "nearest" }); const b = e.getBoundingClientRect(); return [b.x + b.width * ${at[0]}, b.y + b.height * ${at[1]}]`);
  }
  mouse = (type: string, x: number, y: number, more: object = {}) => this.send("Input.dispatchMouseEvent", { type, x, y, ...more });
  async hover(what: string, at?: number[]) {
    const [x, y] = await this.find(what, at);
    await this.mouse("mouseMoved", x - 3, y - 2);
    await this.mouse("mouseMoved", x, y);
  }
  async click(what: string, at?: number[], button = "left", modifiers = 0) {
    const [x, y] = await this.find(what, at);
    await this.clickAt(x, y, button, modifiers);
  }
  async clickAt(x: number, y: number, button = "left", modifiers = 0) {
    await this.mouse("mouseMoved", x, y);
    await this.mouse("mousePressed", x, y, { button, clickCount: 1, buttons: button === "left" ? 1 : 2, modifiers });
    await this.mouse("mouseReleased", x, y, { button, clickCount: 1, modifiers });
    await wait(120);
  }
  async drag(from: [number, number], to: [number, number], steps = 12) {
    await this.mouse("mouseMoved", ...from);
    await this.mouse("mousePressed", ...from, { button: "left", clickCount: 1, buttons: 1 });
    for (let i = 1; i <= steps; i++) {
      await this.mouse("mouseMoved", from[0] + ((to[0] - from[0]) * i) / steps, from[1] + ((to[1] - from[1]) * i) / steps, { button: "left", buttons: 1 });
      await wait(12);
    }
    await this.mouse("mouseReleased", ...to, { button: "left", clickCount: 1 });
    await wait(120);
  }
  /** Such as `Ctrl+KeyK`. */
  async key(keys: string) {
    const parts = keys.split("+");
    const code = parts.pop()!;
    const modifiers = parts.reduce((sum, one) => sum + ({ Alt: 1, Ctrl: 2, Meta: 4, Shift: 8 }[one] ?? 0), 0);
    const letter = /^Key(.)$/.exec(code)?.[1] ?? /^Digit(.)$/.exec(code)?.[1];
    const key = letter ? (modifiers & 8 ? letter : letter.toLowerCase()) : code === "Space" ? " " : code;
    const number = letter ? letter.charCodeAt(0) : NUMBERS[code];
    const about = { code, key, modifiers, windowsVirtualKeyCode: number };
    await this.send("Input.dispatchKeyEvent", code === "Enter" ? { type: "keyDown", text: "\r", ...about } : { type: "rawKeyDown", ...about });
    await this.send("Input.dispatchKeyEvent", { type: "keyUp", ...about });
    await wait(120);
  }
  type = (text: string) => this.send("Input.insertText", { text });

  async picture(format: "webp" | "png", quality?: number, clip?: { x: number; y: number; width: number; height: number }): Promise<Uint8Array> {
    const { data } = await this.send("Page.captureScreenshot", { format, quality, ...(clip ? { clip: { ...clip, scale: 1 } } : {}) });
    return Uint8Array.from(Buffer.from(data, "base64"));
  }
  async close() {
    this.edge.pages.delete(this.session);
    await this.edge.send("Target.closeTarget", { targetId: this.target });
  }
}
