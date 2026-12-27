// Pictures for the image editor: what was fetched, what was saved, and what a search would find.

import type { ImageHit } from "../lib/api";
import { dice } from "./data";

/** Pictures by their address. */
const kept = new Map<string, Blob>();
/** The layers of saved ones, by the id of the clip. */
export const documents = new Map<string, string>();
let next = 1;

export function keep(blob: Blob, address = `picture/${next++}`): string {
  kept.set(address, blob);
  return address;
}
export const pictureAt = (path: string): Blob | undefined => kept.get(path.split("?")[0]);

export const fromBase64 = (text: string) => new Blob([Uint8Array.from(atob(text), (char) => char.charCodeAt(0))], { type: "image/png" });

export async function smaller(blob: Blob, width: number, height: number): Promise<Blob> {
  const picture = await createImageBitmap(blob);
  const canvas = new OffscreenCanvas(width, height);
  const by = Math.max(width / picture.width, height / picture.height);
  canvas.getContext("2d")!.drawImage(picture, (width - picture.width * by) / 2, (height - picture.height * by) / 2, picture.width * by, picture.height * by);
  return canvas.convertToBlob({ type: "image/jpeg", quality: 0.86 });
}

const AUTHORS = ["Marta Lindqvist", "J. Okafor", null, "Tomasz W.", "Public domain archive", "Ines Prado"];
const LICENSES = ["CC0", "CC BY 4.0", "CC BY-SA 4.0", null, "Public domain"];
const SHAPES = [[1920, 1080], [1200, 1600], [1600, 1200], [1000, 1000], [2400, 1000]];

export function imageHits(query: string, page: number): ImageHit[] {
  const random = dice(page * 131 + query.length * 7 + 3);
  const one = <T>(from: T[]) => from[Math.floor(random() * from.length)];
  return Array.from({ length: 24 }, (_, at) => {
    const [width, height] = one(SHAPES);
    const scene = Math.floor(random() * 900);
    return {
      source: one(["openverse", "wikimedia"]), id: `${page}-${at}`, title: `${query} ${at + 1 + page * 24}`, author: one(AUTHORS), license: one(LICENSES),
      pageUrl: `https://example.com/pictures/${page}/${at}`, thumbnail: `/snap/clip-thumb/hit-${scene}`, url: `https://example.com/hit-${scene}.jpg`, width, height,
    };
  });
}
