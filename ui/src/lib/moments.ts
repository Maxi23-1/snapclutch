// Single pictures out of videos, for lists of moments. One hidden player takes them one after the other, so that
// a long list does not hold up what is being watched.

const WIDTH = 192;
/** Seconds until the next in line gets its turn, if a video does not get there. */
const PATIENCE = 8;
/** Pictures that are kept. */
const MOST = 300;

interface Wish {
  picture: Promise<ImageBitmap | null>;
  /** Everybody who asked. Lists are made anew while a picture is still waiting for its turn. */
  wanted: (() => boolean)[];
}
const known = new Map<string, Wish>();
let line: Promise<unknown> = Promise.resolve();
let player: HTMLVideoElement | null = null;
let leaving: ReturnType<typeof setTimeout> | undefined;

/** `src` is a whole address. Answers `null` if there is no picture to be had. */
export function momentOf(src: string, at: number, wanted: () => boolean = () => true): Promise<ImageBitmap | null> {
  const key = `${src} ${at.toFixed(2)}`;
  const before = known.get(key);
  if (before) {
    before.wanted.push(wanted);
    return before.picture;
  }
  const wish: Wish = { wanted: [wanted], picture: Promise.resolve(null) };
  wish.picture = line.then(async () => {
    // Scrolled away or closed before it was its turn.
    const picture = wish.wanted.some((ask) => ask()) ? await take(src, at).catch(() => null) : null;
    wish.wanted = [];
    if (!picture) known.delete(key);
    return picture;
  });
  line = wish.picture;
  known.set(key, wish);
  if (known.size > MOST) known.delete(known.keys().next().value!);
  return wish.picture;
}

async function take(src: string, at: number): Promise<ImageBitmap | null> {
  clearTimeout(leaving);
  player ??= Object.assign(document.createElement("video"), { crossOrigin: "anonymous", muted: true, preload: "auto", playsInline: true });
  const video = player;
  try {
    if (video.error || video.src !== new URL(src, location.href).href) video.src = src;
    // Another try goes on waiting for the same video.
    if (video.readyState < HTMLMediaElement.HAVE_CURRENT_DATA) await heard(video, "loadeddata");
    const to = Math.min(at, Math.max(0, video.duration - 0.05));
    if (Math.abs(video.currentTime - to) > 0.001) {
      const there = heard(video, "seeked");
      video.currentTime = to;
      await there;
    }
    if (!video.videoWidth) return null;
    return await createImageBitmap(video, { resizeWidth: WIDTH, resizeHeight: Math.round((WIDTH * video.videoHeight) / video.videoWidth), resizeQuality: "medium" });
  } finally {
    leaving = setTimeout(() => {
      video.removeAttribute("src");
      video.load();
      player = null;
    }, 4000);
  }
}

const heard = (video: HTMLVideoElement, name: string) =>
  new Promise<void>((done, fail) => {
    const stop = new AbortController();
    const end = (how: () => void) => () => (stop.abort(), clearTimeout(timer), how());
    const timer = setTimeout(end(fail), PATIENCE * 1000);
    video.addEventListener(name, end(done), { signal: stop.signal });
    video.addEventListener("error", end(fail), { signal: stop.signal });
  });
