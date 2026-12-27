// Dragging clips: onto an album inside the window, or out of it into a chat or a folder. Once the pointer
// leaves the window, the system takes over with real files.

import type { Id } from "./api";
import { addToAlbum } from "./actions";
import { call } from "./bridge";
import { app, attempt, toast } from "./state.svelte";
import { t } from "./i18n.svelte";

export const drag = $state<{ ids: Id[]; x: number; y: number; album: Id | null }>({ ids: [], x: 0, y: 0, album: null });

let out = false;
/** Our own files may come back over the window and are not to be added again. */
export const isDraggingOut = () => out;

const FAR = 6;

/** Follows the pointer from here on. `ids` is asked for once it has really moved. */
export function startDrag(event: PointerEvent, ids: () => Id[]) {
  if (event.button !== 0) return;
  const { clientX, clientY } = event;
  const source = event.currentTarget as HTMLElement;
  let begun = false;

  const move = (event: PointerEvent) => {
    if (!begun) {
      if (Math.hypot(event.clientX - clientX, event.clientY - clientY) < FAR) return;
      begun = true;
      // The browser only reports the pointer outside of the window to who holds it. Any earlier, and
      // the buttons inside would not get their clicks.
      source.setPointerCapture(event.pointerId);
      drag.ids = ids();
      document.body.style.cursor = "grabbing";
    }
    const { clientX: x, clientY: y } = event;
    if (x <= 0 || y <= 0 || x >= innerWidth - 1 || y >= innerHeight - 1) return leave(event.shiftKey);
    Object.assign(drag, { x, y, album: document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-album]")?.dataset.album ?? null });
  };
  const stop = () => {
    removeEventListener("pointermove", move);
    removeEventListener("pointerup", drop);
    removeEventListener("pointercancel", stop);
    document.body.style.cursor = "";
    if (begun) {
      // The click that ends a drag is not meant as one.
      const swallow = (event: Event) => event.stopPropagation();
      addEventListener("click", swallow, true);
      setTimeout(() => removeEventListener("click", swallow, true));
    }
    drag.ids = [];
  };
  const drop = () => {
    const album = app.albums.find((one) => one.id === drag.album);
    if (begun && album) {
      addToAlbum(drag.ids, album.id);
      toast(t("album.added", { name: album.name }), { tone: "good" });
    }
    stop();
  };
  // With Shift held, the files go out as they are, with every sound on a track of its own.
  const leave = async (raw: boolean) => {
    const files = [...drag.ids];
    stop();
    out = true;
    await attempt(call("drag_clips", { ids: files, raw }));
    // A drop on our own window is reported a little later.
    setTimeout(() => (out = false), 200);
  };

  addEventListener("pointermove", move);
  addEventListener("pointerup", drop);
  addEventListener("pointercancel", stop);
}
