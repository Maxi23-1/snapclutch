import { describe, expect, test } from "bun:test";
import * as geometry from "../src/image/geometry";
import { History } from "../src/image/history";
import { filled, similar } from "../src/image/pixels";
import { make, newSheet, read, VERSION, write, type Item, type Line, type Point } from "../src/image/sheet";
import { Tracer } from "../src/image/strokes";
import { readStyles, restyled, sampleOf, STYLES } from "../src/image/styles";

const near = (value: number) => expect.closeTo(value, 4) as unknown as number;
const nearly = ([x, y]: Point) => [near(x), near(y)];
const box = (x: number, y: number, width: number, height: number, turn = 0) => ({ x, y, width, height, turn });

describe("geometry", () => {
  test("a point goes into an item and back", () => {
    const item = make("shape", { x: 40, y: 10, width: 200, height: 80, turn: 33, flipX: true });
    for (const point of [[0, 0], [61, 12], [300, -40]] as Point[]) expect(geometry.fromLocal(item, geometry.toLocal(item, point))).toEqual(nearly(point) as Point);
  });

  test("resizing keeps the opposite corner where it is, also when turned", () => {
    for (const turn of [0, 30, 90, 200]) {
      const before = box(100, 100, 200, 100, turn);
      const stays = geometry.cornersOf(before)[0];
      const after = geometry.resized(before, [1, 1], [420, 333]);
      const corner = geometry.cornersOf({ ...after, turn });
      const held = [after.mirrorX ? 1 : 0, after.mirrorY ? 1 : 0];
      const index = held[0] ? (held[1] ? 2 : 1) : held[1] ? 3 : 0;
      expect(corner[index]).toEqual(nearly(stays) as Point);
    }
  });

  test("resizing past the other side mirrors", () => {
    const after = geometry.resized(box(100, 100, 100, 100), [1, 0], [40, 150]);
    expect(after).toMatchObject({ x: 40, width: 60, height: 100, mirrorX: true, mirrorY: false });
  });

  test("resizing with a kept shape or from the middle", () => {
    const kept = geometry.resized(box(0, 0, 200, 100), [1, 1], [400, 120], { keep: true });
    expect([kept.width, kept.height]).toEqual([400, 200]);
    const middle = geometry.resized(box(0, 0, 200, 100), [1, 1], [250, 150], { center: true });
    expect(middle).toMatchObject({ x: -50, y: -50, width: 300, height: 200 });
  });

  test("lines up with edges and middles, but only close by", () => {
    const sheet = newSheet(1000, 500, null, [make("shape", { id: "a", x: 300, y: 100, width: 100, height: 50 })]);
    const guides = geometry.targets(sheet, new Set());
    expect(geometry.snapBox(box(404, 300, 60, 60), guides, 6)).toMatchObject({ x: -4, y: 0 });
    expect(geometry.snapBox(box(420, 300, 33, 33), guides, 6)).toMatchObject({ x: 0, y: 0 });
    expect(geometry.targets(sheet, new Set(["a"])).x).toEqual([0, 500, 1000]);
  });

  test("the bend of a line goes through the point it was pulled to", () => {
    const ends: Point[] = [[0, 0], [100, 0]];
    expect(geometry.bendOf(ends, geometry.bendTo(ends, [50, 30])).middle).toEqual([50, 30]);
    expect(geometry.bendTo(ends, [50, 1])).toBe(0);
    expect(geometry.bendTo([[5, 5], [5, 5]], [9, 9])).toBe(0);
  });

  test("a line knows its ends after it was turned and stretched", () => {
    const line = make("line", { ...geometry.through<Line>([[100, 40], [20, 200]]) });
    expect(geometry.pointsOf(line)).toEqual([[100, 40], [20, 200]]);
    const flat = make("line", { ...geometry.through<Line>([[10, 50], [90, 50]]) });
    expect(geometry.pointsOf({ ...flat, turn: 90 })[0]).toEqual(nearly([50, 10]) as Point);
  });

  test("hits what is drawn, and the inside of an empty frame only as a last choice", () => {
    const frame = make("shape", { id: "frame", x: 0, y: 0, width: 200, height: 200, fill: null, size: 4 });
    const under = make("sticker", { id: "under", x: 80, y: 80, width: 40, height: 40 });
    const any = () => true;
    expect(geometry.itemAt([under, frame], [100, 100], 4, any)?.id).toBe("under");
    expect(geometry.itemAt([under, frame], [2, 100], 4, any)?.id).toBe("frame");
    expect(geometry.itemAt([under, frame], [30, 100], 4, any)?.id).toBe("frame");
    expect(geometry.itemAt([under, frame], [260, 100], 4, any)).toBeNull();
  });

  test("order: the ground stays at the bottom, and a block moves past one other", () => {
    const items = ["ground", "a", "b", "c"].map((id) => (id === "ground" ? make("picture", { id, locked: true }) : make("sticker", { id })));
    const order = (chosen: string[], to: "front" | "back" | "up" | "down") => geometry.reordered(items, new Set(chosen), to).map((item) => item.id).join(" ");
    expect(order(["c"], "back")).toBe("ground c a b");
    expect(order(["a"], "front")).toBe("ground b c a");
    expect(order(["a", "b"], "up")).toBe("ground c a b");
    expect(order(["c"], "up")).toBe("ground a b c");
    expect(order(["b", "c"], "down")).toBe("ground b c a");
  });

  test("the same distance between three boxes", () => {
    const by = geometry.spread(new Map([["a", box(0, 0, 10, 10)], ["b", box(12, 0, 10, 10)], ["c", box(90, 0, 10, 10)]]), "x");
    expect(by.get("b")).toEqual([33, 0]);
    expect(geometry.spread(new Map([["a", box(0, 0, 10, 10)]]), "x").size).toBe(0);
  });

  test("four quarters and two mirrors bring everything back", () => {
    const items: Item[] = [make("shape", { x: 10, y: 20, width: 50, height: 30, turn: 15 }), make("magnifier", { x: 200, y: 60, width: 80, height: 80, from: [40, -20] })];
    const sheet = newSheet(640, 360, null, items);
    const turned = [1, 1, 1, 1].reduce((now) => geometry.quarter(now, 1), sheet);
    const mirrored = geometry.mirrored(geometry.mirrored(sheet, "x"), "x");
    for (const after of [turned, mirrored]) {
      expect([after.width, after.height]).toEqual([640, 360]);
      after.items.forEach((item, at) => {
        expect([item.x, item.y]).toEqual(nearly([items[at].x, items[at].y]) as Point);
        expect(geometry.upright(item.turn)).toBeCloseTo(items[at].turn, 6);
      });
    }
    expect((turned.items[1] as Extract<Item, { kind: "magnifier" }>).from).toEqual(nearly([40, -20]) as Point);
  });

  test("cropping moves everything, and nothing is lost", () => {
    const sheet = geometry.cropped(newSheet(800, 600, null, [make("sticker", { x: 10, y: 10 }), make("sticker", { x: 500, y: 300 })]), { x: 100, y: 50, width: 300, height: 200 });
    expect([sheet.width, sheet.height]).toEqual([300, 200]);
    expect(sheet.items.map((item) => [item.x, item.y])).toEqual([[-90, -40], [400, 250]]);
  });
});

describe("history", () => {
  test("goes back and forth", () => {
    const history = new History(0);
    history.change(1);
    history.change(2);
    expect([history.undo(), history.undo(), history.undo()]).toEqual([1, 0, 0]);
    expect([history.redo(), history.redo(), history.redo()]).toEqual([1, 2, 2]);
    history.undo();
    history.change(5);
    expect(history.canRedo).toBe(false);
    expect(history.undo()).toBe(1);
  });

  test("dragging is one step, and can be called off", () => {
    const history = new History(0);
    for (const at of [1, 2, 3]) history.change(at, false);
    expect(history.isOpen).toBe(true);
    history.settle();
    expect(history.undo()).toBe(0);
    history.change(8, false);
    history.settle(false);
    expect(history.now).toBe(0);
    expect(history.canUndo).toBe(false);
  });

  test("dragging back to where it was leaves no step", () => {
    const history = new History(0);
    history.change(1, false);
    history.change(0, false);
    history.settle();
    expect(history.canUndo).toBe(false);
  });

  test("undo in the middle of a drag takes back that drag", () => {
    const history = new History(0);
    history.change(1);
    history.change(2, false);
    expect(history.undo()).toBe(1);
  });

  test("keeps many steps, but not without end", () => {
    const history = new History(0);
    for (let at = 1; at <= 2500; at++) history.change(at);
    let steps = 0;
    while (history.canUndo) history.undo(), steps++;
    expect(steps).toBe(2000);
  });
});

describe("document", () => {
  const picture = "data:image/png;base64,AAAA";
  const sheet = newSheet(640, 360, "#ffffff", [
    make("picture", { id: "p", image: "i", width: 640, height: 360, locked: true, cuts: [{ x: 0.5, y: 0.5, tolerance: 0.3, everywhere: true }], credit: { author: "Someone", license: "CC0", source: "openverse", page: "https://example.com" } }),
    make("stroke", { id: "s", points: [0, 0, 1, 10, 10, 0.5], natural: [10, 10], holes: [{ natural: [10, 10], points: [1, 1, 2, 2], size: 4 }] }),
    make("bubble", { id: "b", text: "Hello", shadow: { blur: 4, distance: 2, color: "#000000", opacity: 0.4 } }),
    make("magnifier", { id: "m", from: [-40, 20] }),
  ]);
  const text = write(sheet, { i: picture, unused: picture });

  test("comes back exactly as it was, without pictures that nobody uses", () => {
    expect(read(text)).toEqual({ sheet, images: { i: picture }, damaged: false });
    expect(JSON.parse(text).version).toBe(VERSION);
  });

  test("nothing that is no document is opened", () => {
    for (const wrong of ["", "{", "null", "[]", "5", "{}", '{"version":1}', JSON.stringify({ ...sheet, version: VERSION + 1 }), JSON.stringify({ ...sheet, width: 0 }), JSON.stringify({ ...sheet, height: 1e9 }), JSON.stringify({ ...sheet, items: "none" })]) expect(read(wrong)).toBeNull();
  });

  test("broken items are left out and the others stay", () => {
    const broken = { ...JSON.parse(text), items: [...sheet.items, null, 7, {}, { kind: "dragon" }, { kind: "picture", image: "gone" }, { kind: "stroke", points: [1, 2] }, { kind: "polygon", points: [1, 2, 3] }, { kind: "sticker", sign: "" }] };
    const found = read(JSON.stringify(broken))!;
    expect(found.damaged).toBe(true);
    expect(found.sheet.items).toEqual(sheet.items);
  });

  test("wrong fields become the usual ones", () => {
    const odd = { version: 1, width: 100, height: 100, background: "red; url(x)", frame: { padding: 99, colors: ["#zz", 4], ratio: "wide" }, items: [
      { kind: "text", id: "t", text: 5, font: null, color: "javascript:", x: "left", letters: -3, opacity: 12, shadow: "big", holes: [{}, 3], blend: "burn" },
      { kind: "text", id: "t", text: "two", loose: "yes" },
      { kind: "line", points: [1, 2, 3], bend: null },
    ] };
    const { sheet: found } = read(JSON.stringify(odd))!;
    expect(found.background).toBeNull();
    expect(found.frame).toMatchObject({ padding: 0.5, ratio: null });
    expect(found.items[0]).toMatchObject({ text: "", color: "#ff3b30", x: 0, letters: 1, opacity: 1, shadow: null, holes: [], blend: "normal" });
    expect(new Set(found.items.map((item) => item.id)).size).toBe(3);
    expect((found.items[2] as Line).points).toHaveLength(4);
  });

  test("random damage never breaks it", () => {
    let seed = 7;
    const random = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
    const junk = [null, "x", -1, 1e308, [], {}, true, NaN, [[1]], "#ffffff"];
    const damage = (value: unknown): unknown => {
      if (random() < 0.06) return junk[Math.floor(random() * junk.length)];
      if (Array.isArray(value)) return value.map(damage);
      return value && typeof value === "object" ? Object.fromEntries(Object.entries(value).map(([name, one]) => [name, damage(one)])) : value;
    };
    for (let turn = 0; turn < 2000; turn++) {
      const found = read(JSON.stringify(damage(JSON.parse(text))));
      if (!found) continue;
      for (const item of found.sheet.items) {
        expect([item.x, item.y, item.width, item.height, item.turn, item.opacity].every(Number.isFinite)).toBe(true);
        expect(Array.isArray(item.holes)).toBe(true);
      }
    }
  });
});

describe("colours and strokes", () => {
  /** Left half white, right half black, and a white dot in the black. */
  const [width, height] = [20, 10];
  const data = new Uint8ClampedArray(width * height * 4);
  for (let at = 0; at < width * height; at++) data.set(at % width < 10 || at === 4 * width + 15 ? [255, 255, 255, 255] : [0, 0, 0, 255], at * 4);
  const count = (mask: Uint8ClampedArray) => mask.reduce((sum, value) => sum + (value > 127 ? 1 : 0), 0);

  test("takes what is connected, or the colour everywhere", () => {
    expect(count(similar(data, width, height, { x: 0.1, y: 0.1, tolerance: 0.1, everywhere: false }))).toBe(100);
    const all = similar(data, width, height, { x: 0.1, y: 0.1, tolerance: 0.1, everywhere: true });
    expect(count(all)).toBe(101);
    expect(filled(all, width, height)).toEqual({ x: 0, y: 0, width: 16, height: 10 });
    expect(filled(new Uint8ClampedArray(200), width, height)).toBeNull();
  });

  test("a stroke ends where the hand lets go, however much it is smoothed", () => {
    const tracer = new Tracer(8, 0.9, true);
    for (let at = 0; at <= 20; at++) tracer.add([at * 10, 0], null, at * 8);
    tracer.finish([200, 0]);
    expect(tracer.points.slice(-3, -1)).toEqual([200, 0]);
    expect(tracer.points.every(Number.isFinite)).toBe(true);
  });

  test("a mouse that tells its place more often draws the same thickness", () => {
    const end = (step: number) => {
      const tracer = new Tracer(8, 0, true);
      for (let time = 0; time <= 400; time += step) tracer.add([time * 3, 0], null, time);
      return tracer.points.at(-1)!;
    };
    expect(Math.abs(end(1) - end(8))).toBeLessThan(0.06);
  });

  test("styles fit the size of the picture, and survive nonsense", () => {
    const styles = restyled(STYLES, "arrow", { size: 40, color: "#00ff00" } as Partial<Item>, 2);
    expect((sampleOf("arrow", styles, 1) as Line).size).toBe(20);
    expect((sampleOf("line", styles, 1) as Line).color).toBe("#00ff00");
    for (const text of [null, "", "{", "[]", '{"arrow":5}', '{"arrow":{"size":"thick","color":7}}']) expect((sampleOf("arrow", readStyles(text), 1) as Line).size).toBeGreaterThan(0);
  });
});
