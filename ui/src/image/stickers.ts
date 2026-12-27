// Drawings of our own, on a grid of 100, and the emoji that people reach for. More of them come from the
// system's own list, which can be typed into the search field.

export interface Drawing {
  color: string;
  path: string;
  /** Lines instead of a filled form, of this width. */
  line?: number;
  /** Something on top in another colour. */
  over?: { color: string; path: string; line?: number };
}

export const DRAWINGS = {
  check: { color: "#2fb457", path: "M18 54 40 76 84 26", line: 17 },
  cross: { color: "#f0382b", path: "M23 23 77 77M77 23 23 77", line: 17 },
  bang: { color: "#f0382b", path: "M50 14V58M50 82V83", line: 18 },
  question: { color: "#2f7df0", path: "M32 32C34 14 68 12 69 34 70 50 50 49 50 63M50 84V85", line: 16 },
  heart: { color: "#ff3b5c", path: "M50 87C14 62 8 44 13 29 19 12 41 11 50 29 59 11 81 12 87 29 92 44 86 62 50 87Z" },
  star: { color: "#ffc21a", path: "M50 9 62 37 92 40 69 60 76 90 50 74 24 90 31 60 8 40 38 37Z" },
  bolt: { color: "#ffc21a", path: "M60 6 20 56H46L38 94 80 40H53Z" },
  crown: { color: "#ffc21a", path: "M12 78 8 28 31 48 50 16 69 48 92 28 88 78Z", over: { color: "#e2503a", path: "M50 58V59M28 62V63M72 62V63", line: 9 } },
  burst: { color: "#ff5a36", path: "M50 4 58 25 77 12 74 35 97 36 79 50 95 67 73 66 74 90 56 75 45 96 38 74 17 86 24 64 3 61 21 47 7 29 30 32 30 9 45 24Z", over: { color: "#ffd23f", path: "M50 26 56 40 70 38 62 50 71 62 57 61 50 75 43 61 29 62 38 50 30 38 44 40Z" } },
  flag: { color: "#f0382b", path: "M26 14C46 4 56 26 82 14V56C56 68 46 46 26 56Z", over: { color: "#3a3f46", path: "M24 10V92", line: 7 } },
  target: { color: "#f0382b", path: "M50 8A42 42 0 1 1 49.900 8ZM50 24A26 26 0 1 0 50.100 24Z", over: { color: "#f0382b", path: "M50 40A10 10 0 1 1 49.900 40Z" } },
  skull: { color: "#f4f4ef", path: "M50 8C22 8 10 28 13 48 15 60 22 64 26 68V84H40V76H46V84H54V76H60V84H74V68C78 64 85 60 87 48 90 28 78 8 50 8Z", over: { color: "#24262a", path: "M34 34A11 12 0 1 1 33.900 34ZM66 34A11 12 0 1 1 65.900 34ZM50 58 55 67H45Z" } },
} satisfies Record<string, Drawing>;
export type DrawingName = keyof typeof DRAWINGS;
export const DRAWING_NAMES = Object.keys(DRAWINGS) as DrawingName[];
export const drawingOf = (sign: string): Drawing | null => (sign.startsWith(":") ? ((DRAWINGS as Record<string, Drawing>)[sign.slice(1)] ?? null) : null);

export const EMOJI: Record<string, string> = {
  faces: "😂 🤣 😭 😎 😍 🤔 😱 😡 🤯 😴 🥲 😏 🙄 😬 🤡 💀 👻 👽 🤖 😈",
  hands: "👍 👎 👏 🙏 💪 👀 👉 👈 👆 👇 ✌️ 🤝 🫡 🫶 🤌 ✋",
  play: "🔥 💯 🏆 🥇 🎯 🎮 🕹️ 💥 ⚡ 💎 👑 🚀 🎉 💣 🗡️ 🛡️",
  signs: "❤️ 💔 ⭐ ✅ ❌ ❗ ❓ ⚠️ 🚫 🔒 🔍 💡 📌 🔔 ⏰ 💬",
};
