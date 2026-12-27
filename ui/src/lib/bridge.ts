import { invoke } from "@tauri-apps/api/core";
import * as events from "@tauri-apps/api/event";
import type { Address, AppError, Commands, Events } from "./api";

type Arguments<K extends keyof Commands> = Commands[K][0];
type Result<K extends keyof Commands> = Commands[K][1];

export const inApp = "__TAURI_INTERNALS__" in window;

/** Runs a command on the Rust side. Rejects with an {@link AppError}. */
export async function call<K extends keyof Commands>(
  command: K,
  args: Arguments<K> = {} as Arguments<K>,
): Promise<Result<K>> {
  if (inApp) {
    try {
      return await invoke(command, args as Record<string, unknown>);
    } catch (error) {
      throw toAppError(error);
    }
  }
  if (import.meta.env.DEV) {
    const { mock } = await import("../mock/mock");
    return (await mock(command, args)) as Result<K>;
  }
  throw { kind: "other" } satisfies AppError;
}

export async function listen<K extends keyof Events>(event: K, handle: (payload: Events[K]) => void): Promise<() => void> {
  if (inApp) return events.listen<Events[K]>(event, ({ payload }) => handle(payload));
  if (import.meta.env.DEV) {
    const { onMock } = await import("../mock/mock");
    return onMock(event, handle);
  }
  return () => {};
}

function toAppError(error: unknown): AppError {
  if (error && typeof error === "object" && "kind" in error) return error as AppError;
  return { kind: "other", detail: String(error) };
}

// Windows does not let a page load from protocols of its own, so there it looks like a server.
const BASE = inApp ? (navigator.userAgent.includes("Windows") ? "http://snap.localhost/" : "snap://localhost/") : "/snap/";

/** Where the page finds the bytes of an {@link Address}. */
export function address(path: Address): string {
  return BASE + path;
}

export type WindowAction = "minimize" | "toggleMaximize" | "close";

export async function windowAction(action: WindowAction) {
  if (!inApp) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow()[action]();
}

/** Reports whether the window fills the screen, now and after every change. */
export async function onMaximized(handle: (maximized: boolean) => void) {
  if (!inApp) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const window = getCurrentWindow();
  const look = async () => handle(await window.isMaximized());
  look();
  window.onResized(look);
}

/** Makes everything larger or smaller, the way a browser does, so that no measurement goes wrong. */
export async function setZoom(scale: number) {
  if (inApp) {
    const { getCurrentWebview } = await import("@tauri-apps/api/webview");
    await getCurrentWebview().setZoom(scale);
  } else {
    document.documentElement.style.setProperty("zoom", String(scale));
  }
}

export async function pickFiles(
  options: { folder?: boolean; many?: boolean; filters?: { name: string; extensions: string[] }[] } = {},
): Promise<string[]> {
  if (!inApp) return import.meta.env.DEV ? [options.folder ? "D:\\Clips" : "C:\\Videos\\holiday race.mp4"] : [];
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: options.folder ?? false, multiple: options.many ?? false, filters: options.filters });
  return picked === null ? [] : Array.isArray(picked) ? picked : [picked];
}

export async function pickSavePath(name: string, extension: string): Promise<string | null> {
  if (!inApp) return import.meta.env.DEV ? `C:\\Videos\\${name}` : null;
  const { save } = await import("@tauri-apps/plugin-dialog");
  return save({ defaultPath: name, filters: [{ name: extension.toUpperCase(), extensions: [extension] }] });
}

/** Files dragged onto the window. The web view hides their paths, so the shell reports them. */
export type FileDrop = { type: "leave" } | { type: "over"; x: number; y: number } | { type: "drop"; x: number; y: number; paths: string[] };

export async function onFileDrop(handle: (event: FileDrop) => void) {
  if (!inApp) return;
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  await getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (payload.type === "leave") return handle({ type: "leave" });
    const [x, y] = [payload.position.x / devicePixelRatio, payload.position.y / devicePixelRatio];
    if (payload.type === "drop") handle({ type: "drop", x, y, paths: payload.paths });
    else handle({ type: "over", x, y });
  });
}
