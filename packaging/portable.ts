// Packs the finished Windows build as a version that needs no installation:
//   bun packaging/portable.ts
// Run it after the installer was made. Leaves target/bundle/Snapclutch_<version>_x64-portable.zip.

import { $ } from "bun";
import { cpSync, existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

if (process.platform !== "win32") throw new Error("the portable version is only for Windows");

const root = join(import.meta.dir, "..");
const target = process.env.CARGO_TARGET_DIR ?? join(root, "target");
const bundle = join(root, "target", "bundle");
const cargo = Bun.TOML.parse(await Bun.file(join(root, "Cargo.toml")).text()) as { workspace: { package: { version: string } } };
const name = `Snapclutch_${cargo.workspace.package.version}_x64-portable.zip`;

const README = `Snapclutch, portable version

Open snapclutch.exe. Your settings are kept in the folder "data", next to it, so you can move or copy the
whole Snapclutch folder, also to a USB stick. Clips go to the folder that you choose in the settings.

Keep it in a place where you may save files, such as your desktop. "Program Files" is not one.

To update, download the new version, close Snapclutch and copy the new files over the old ones. The folder
"data" is not touched. To remove it, delete the folder.

https://github.com/Maxi23-1/snapclutch
`;

const portable = join(bundle, "portable");
const folder = join(portable, "Snapclutch");
rmSync(portable, { recursive: true, force: true });
mkdirSync(folder, { recursive: true });
const files = [
  [join(target, "release", "snapclutch.exe"), "snapclutch.exe"],
  [join(root, "LICENSE"), "LICENSE.txt"],
] as const;
for (const [from, to] of files) {
  if (!existsSync(from)) throw new Error(`${from} is missing: build the installer first`);
  cpSync(from, join(folder, to));
}
// Notepad on older systems wants both characters at the end of a line.
const text = (file: string, content: string) => writeFileSync(join(folder, file), content.replaceAll("\n", "\r\n"));
text("README.txt", README);
text("portable.txt", 'While this file is here, Snapclutch keeps everything in the folder "data" next to it.\n');

const zip = join(bundle, name);
rmSync(zip, { force: true });
// The one that comes with Windows. The tar of Git, which may come first, cannot write zip files.
const tar = join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
await $`${tar} -a -c -f ${zip} -C ${portable} Snapclutch`;
rmSync(portable, { recursive: true, force: true });
console.log(zip);
