import type { IconName } from "../components/Icon.svelte";

export interface MenuItem {
  label: string;
  icon?: IconName;
  /** Name of a colour in app.css for the icon. */
  colour?: string;
  /** An address of a small picture instead of an icon. */
  image?: string;
  /** Small text at the end, such as a number or the key that does the same. */
  note?: string;
  checked?: boolean;
  danger?: boolean;
  disabled?: boolean;
  /** Draws a line above. */
  divided?: boolean;
  /** Keeps the menu open, for lists of switches. */
  stay?: boolean;
  run?: () => void;
  /** A function when the items change while the menu is open. */
  items?: MenuItem[] | (() => MenuItem[]);
}

export interface OpenMenu {
  /** The box it belongs to, or a point. */
  anchor: { left: number; top: number; right: number; bottom: number };
  /** Lines up with the end of the anchor instead of its start. */
  end: boolean;
  minWidth: number;
  items: () => MenuItem[];
  opener: HTMLElement | null;
}

export const menu = $state<{ open: OpenMenu | null }>({ open: null });

/** Opens under the element that was clicked. */
export function openMenu(event: Event, items: () => MenuItem[], options: { end?: boolean } = {}) {
  event.preventDefault();
  const opener = event.currentTarget as HTMLElement;
  if (menu.open?.opener === opener) return closeMenu();
  const box = opener.getBoundingClientRect();
  menu.open = { anchor: box, end: options.end ?? false, minWidth: box.width, items, opener };
}

/** Opens at the pointer for a right click, or at the element when the menu key was pressed. */
export function openContextMenu(event: MouseEvent, items: () => MenuItem[]) {
  event.preventDefault();
  event.stopPropagation();
  const opener = event.currentTarget as HTMLElement;
  let [x, y] = [event.clientX, event.clientY];
  if (event.button !== 2 || (!x && !y)) {
    const box = opener.getBoundingClientRect();
    [x, y] = [box.left + Math.min(24, box.width / 2), box.top + Math.min(24, box.height / 2)];
  }
  menu.open = { anchor: { left: x, top: y, right: x, bottom: y }, end: false, minWidth: 0, items, opener };
}

export function closeMenu() {
  menu.open?.opener?.focus?.({ preventScroll: true });
  menu.open = null;
}
