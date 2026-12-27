// A dot of colour for every place that things come from, close to what people know it by. No signs of others.

const COLOURS: Record<string, string> = {
  youtube: "#f4473c",
  youtubemusic: "#f0447c",
  tiktok: "#35c9d3",
  instagram: "#d757b0",
  soundcloud: "#f77e2d",
  deezer: "#a467f0",
  spotify: "#35c667",
  tidal: "#6d9fd8",
  applemusic: "#f2607b",
  myinstants: "#e0a53a",
  voicemod: "#4c8df5",
};

export const sourceColour = (id: string) => COLOURS[id] ?? "var(--import)";
