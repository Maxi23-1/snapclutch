// What a clip's file will be called, for the example in the settings. The Rust side makes the real one.

export const PIECES = ["game", "date", "time", "title"] as const;
export type Piece = (typeof PIECES)[number];

const two = (value: number) => String(value).padStart(2, "0");

export function fileName(template: string, values: Partial<Record<Piece, string>>, at: Date): string {
  const all: Record<Piece, string> = {
    game: "",
    title: "",
    date: `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`,
    time: `${two(at.getHours())}-${two(at.getMinutes())}-${two(at.getSeconds())}`,
    ...values,
  };
  return template
    .replace(/\{(\w+)\}/g, (whole, piece) => all[piece as Piece] ?? whole)
    .replace(/[\\/:*?"<>|]/g, "-")
    .replace(/\s+/g, " ")
    .trim();
}
