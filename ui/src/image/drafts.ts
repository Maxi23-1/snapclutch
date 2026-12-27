// Keeps an unsaved picture while the window is closed, because the window is gone completely then.

import type { Id as ImageId, Sheet } from "./sheet";

export interface Draft {
  clip: string | null;
  title: string;
  sheet: Sheet;
  images: [ImageId, Blob][];
  at: number;
}

const [NAME, STORE, KEY] = ["snapclutch.image", "drafts", "last"];

const open = () =>
  new Promise<IDBDatabase>((done, fail) => {
    const asked = indexedDB.open(NAME, 1);
    asked.onupgradeneeded = () => asked.result.createObjectStore(STORE);
    asked.onsuccess = () => done(asked.result);
    asked.onerror = () => fail(asked.error);
  });

async function use<T>(mode: IDBTransactionMode, ask: (store: IDBObjectStore) => IDBRequest<T>): Promise<T | null> {
  try {
    const base = await open();
    return await new Promise<T>((done, fail) => {
      const work = base.transaction(STORE, mode);
      const asked = ask(work.objectStore(STORE));
      work.oncomplete = () => (base.close(), done(asked.result));
      work.onerror = work.onabort = () => (base.close(), fail(work.error));
    });
  } catch {
    // Without a place to keep it, the picture is only safe once it is saved.
    return null;
  }
}

export const keepDraft = (draft: Draft) => use("readwrite", (store) => store.put(structuredClone(draft), KEY));
export const readDraft = () => use<Draft | undefined>("readonly", (store) => store.get(KEY));
export const dropDraft = () => use("readwrite", (store) => store.delete(KEY));
