// The smallest WebM file a browser can play and seek in: one VP8 track, one cluster per key frame.

export interface Frame {
  /** Milliseconds. */
  at: number;
  key: boolean;
  data: Uint8Array;
}

type Part = Uint8Array | Part[];

function size(value: number): Uint8Array {
  // Always eight bytes long, which is allowed and saves thinking.
  const bytes = new Uint8Array(8);
  new DataView(bytes.buffer).setBigUint64(0, BigInt(value) | (1n << 56n));
  return bytes;
}

const lengthOf = (part: Part): number => (part instanceof Uint8Array ? part.length : part.reduce((sum, one) => sum + lengthOf(one), 0));

function hex(id: number): Uint8Array {
  const text = id.toString(16);
  return new Uint8Array(text.match(/../g)!.map((pair) => parseInt(pair, 16)));
}

const element = (id: number, ...content: Part[]): Part => [hex(id), size(lengthOf(content)), content];

function number(value: number): Uint8Array {
  const bytes = new Uint8Array(4);
  new DataView(bytes.buffer).setUint32(0, value);
  return bytes;
}
function float(value: number): Uint8Array {
  const bytes = new Uint8Array(8);
  new DataView(bytes.buffer).setFloat64(0, value);
  return bytes;
}
const text = (value: string) => new TextEncoder().encode(value);

function block(frame: Frame, start: number): Part {
  const head = new Uint8Array(4);
  head[0] = 0x81;
  new DataView(head.buffer).setInt16(1, frame.at - start);
  head[3] = frame.key ? 0x80 : 0;
  return element(0xa3, head, frame.data);
}

export function webm(frames: Frame[], width: number, height: number, duration: number): Blob {
  const clusters: { at: number; part: Part }[] = [];
  for (let from = 0; from < frames.length; ) {
    let to = from + 1;
    while (to < frames.length && !frames[to].key && frames[to].at - frames[from].at < 30_000) to++;
    const start = frames[from].at;
    clusters.push({ at: start, part: element(0x1f43b675, element(0xe7, number(start)), ...frames.slice(from, to).map((frame) => block(frame, start))) });
    from = to;
  }
  const info = element(0x1549a966, element(0x2ad7b1, number(1_000_000)), element(0x4489, float(duration * 1000)), element(0x4d80, text("mock")), element(0x5741, text("mock")));
  const tracks = element(
    0x1654ae6b,
    element(0xae, element(0xd7, number(1)), element(0x73c5, number(1)), element(0x83, number(1)), element(0x86, text("V_VP8")), element(0xe0, element(0xb0, number(width)), element(0xba, number(height)))),
  );
  const cues = (first: number) => {
    let place = first;
    return element(
      0x1c53bb6b,
      ...clusters.map(({ at, part }) => {
        const cue = element(0xbb, element(0xb3, number(at)), element(0xb7, element(0xf7, number(1)), element(0xf1, number(place))));
        place += lengthOf(part);
        return cue;
      }),
    );
  };
  // All numbers have a fixed length, so the index is as long as it will be before it is filled in.
  const before = lengthOf([info, tracks, cues(0)]);
  const segment = element(0x18538067, info, tracks, cues(before), ...clusters.map(({ part }) => part));
  const head = element(0x1a45dfa3, element(0x4286, number(1)), element(0x42f7, number(1)), element(0x42f2, number(4)), element(0x42f3, number(8)), element(0x4282, text("webm")), element(0x4287, number(4)), element(0x4285, number(2)));
  return new Blob([head, segment].flat(Infinity as 1) as BlobPart[], { type: "video/webm" });
}
