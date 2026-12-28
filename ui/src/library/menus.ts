import type { Id, LibraryClip } from "../lib/api";
import { copyFiles, copyManyToFit, copyToFit, deleteForever, editPicture, newAlbum, openClip, openInEditor, restore, saveAs, setFavorite, toggleAlbum, trash, whole } from "../lib/actions";
import { address, call } from "../lib/bridge";
import { megabytes } from "../lib/format";
import { maybe, t } from "../lib/i18n.svelte";
import type { MenuItem } from "../lib/menu.svelte";
import { nav } from "../lib/nav.svelte";
import { app, attempt, updateClip } from "../lib/state.svelte";
import { askName } from "../lib/sheets.svelte";

export const presetName = (name: string) => maybe(`preset.${name}`, name);

const clipsOf = (ids: Id[]) => ids.map((id) => app.clipById.get(id)).filter((clip) => clip !== undefined);

export const albumItems = (ids: Id[]): MenuItem[] => [
  ...app.albums.map((album) => ({
    label: album.name,
    icon: "album" as const,
    checked: clipsOf(ids).every((clip) => clip.albums.includes(album.id)),
    stay: true,
    run: () => toggleAlbum(ids, album.id),
  })),
  { label: t("album.new"), icon: "plus", divided: app.albums.length > 0, run: () => newAlbum(ids) },
];

export const gameItems = (ids: Id[]): MenuItem[] => {
  const same = (game: Id | null) => clipsOf(ids).every((clip) => clip.game === game);
  const put = (game: Id | null) => ids.forEach((id) => updateClip(id, { game }));
  return [
    ...app.games.toSorted((a, b) => b.clips - a.clips).map((game) => ({
      label: game.name,
      image: game.icon ? address(`icon/${game.id}`) : undefined,
      icon: "games" as const,
      checked: same(game.id),
      run: () => put(game.id),
    })),
    { label: t("clip.noGame"), icon: "system", divided: true, checked: same(null), run: () => put(null) },
  ];
};

export async function rename(clip: LibraryClip) {
  const title = (await askName({ title: t("clip.rename"), label: t("clip.title"), value: clip.title }))?.trim();
  if (title) updateClip(clip.id, { title });
}

/** Everything that can be done with these clips. */
export function clipMenu(ids: Id[]): MenuItem[] {
  const [first] = clipsOf(ids);
  if (!first) return [];
  const one = ids.length === 1 ? first : null;
  if (first.trashed !== null) {
    return [
      { label: t("clip.restore"), icon: "reset", run: () => restore(ids) },
      { label: t("clip.deleteForever"), icon: "trash", danger: true, run: () => deleteForever(ids) },
    ];
  }
  const { targetMb, presets } = app.settings.export;
  const video = clipsOf(ids).some((clip) => clip.kind !== "screenshot");
  const favorite = clipsOf(ids).every((clip) => clip.favorite);
  return [
    ...(one ? [{ label: t("action.open"), icon: "play" as const, note: "↵", run: () => openClip(one.id) }] : []),
    ...(one ? [video ? { label: t("clip.edit"), icon: "editor" as const, note: "E", run: () => openInEditor(one) } : { label: t("clip.editPicture"), icon: "brush" as const, note: "E", run: () => editPicture(one.id) }] : []),
    ...(video
      ? [
          { label: t("clip.copyFit", { size: megabytes(targetMb) }), icon: "copy" as const, colour: "--accent-text", note: "C", divided: !!one, run: () => copyManyToFit(ids) },
          ...(one
            ? [{ label: t("clip.copyOther"), icon: "smaller" as const, items: presets.map((preset) => ({ label: presetName(preset.name), note: megabytes(preset.mb), run: () => copyToFit(whole(one), preset.mb) })) }]
            : []),
        ]
      : []),
    { label: video ? t("clip.copyFile") : t("action.copy"), icon: "copy", divided: !video, run: () => copyFiles(ids, true) },
    ...(one ? [{ label: t("action.saveAs"), icon: "save" as const, run: () => saveAs(whole(one)) }] : []),
    { label: favorite ? t("clip.unfavorite") : t("clip.favorite"), icon: favorite ? "starFull" : "star", colour: "--star", note: "F", divided: true, run: () => setFavorite(ids, !favorite) },
    { label: t("album.addTo"), icon: "albumAdd", items: () => albumItems(ids) },
    { label: t("clip.setGame"), icon: "games", items: () => gameItems(ids) },
    ...(one
      ? [
          { label: t("clip.rename"), icon: "pencil" as const, note: "F2", run: () => rename(one) },
          { label: t(`clip.reveal.${app.platform}`), icon: "folder" as const, run: () => attempt(call("reveal_clip", { id: one.id })) },
          ...(one.game ? [{ label: t("clip.gameSettings"), icon: "settings" as const, run: () => nav.go({ page: "games", game: one.game! }) }] : []),
        ]
      : []),
    { label: t("clip.trash"), icon: "trash", danger: true, divided: true, note: "Del", run: () => trash(ids) },
  ];
}
