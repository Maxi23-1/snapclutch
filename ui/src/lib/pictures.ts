// Where the picture of a clip is. An address is kept by the browser for days, and a screenshot can be edited, so
// its address says which version is meant.

import type { LibraryClip } from "./api";
import { address } from "./bridge";

export const pictureOf = (clip: Pick<LibraryClip, "id" | "kind" | "bytes">, what: "clip" | "clip-thumb" = "clip-thumb") =>
  address(`${what}/${clip.id}${clip.kind === "screenshot" ? `?v=${clip.bytes}` : ""}`);
