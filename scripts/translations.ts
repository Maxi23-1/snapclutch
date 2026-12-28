// Checks the translations of the window and the tray against the English texts.
//   bun scripts/translations.ts            all languages
//   bun scripts/translations.ts es pt-BR   only these
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

type Texts = Record<string, string>;
const root = join(import.meta.dir, "..");
const folders = ["ui/src/i18n", "app/tray"];
const plural = /_(zero|one|two|few|many|other)$/;
const names = (text: string) => [...new Set(text.match(/\{\w+\}/g) ?? [])].sort().join(" ");
const wanted = process.argv.slice(2);
let problems = 0;

for (const folder of folders) {
  const read = (code: string): Texts => JSON.parse(readFileSync(join(root, folder, `${code}.json`), "utf8"));
  const english = read("en");
  const counted = new Set(Object.keys(english).filter((key) => key.endsWith("_other") && key.replace(/_other$/, "_one") in english).map((key) => key.replace(plural, "")));
  const codes = readdirSync(join(root, folder)).filter((file) => file.endsWith(".json") && file !== "en.json").map((file) => file.slice(0, -5));
  for (const code of codes.filter((code) => !wanted.length || wanted.includes(code))) {
    const say = (text: string) => (problems++, console.log(`${folder}/${code}.json: ${text}`));
    const texts = read(code);
    const forms = new Intl.PluralRules(code).resolvedOptions().pluralCategories;
    const expected = new Map<string, string>();
    for (const [key, text] of Object.entries(english)) if (!counted.has(key.replace(plural, ""))) expected.set(key, text);
    for (const base of counted) for (const form of forms) expected.set(`${base}_${form}`, english[`${base}_other`]);
    for (const [key, text] of expected) {
      const own = texts[key];
      if (own === undefined) say(`${key} is missing`);
      else if (typeof own !== "string" || (!own.trim() && text.trim())) say(`${key} is empty`);
      // "One clip" may leave out the number.
      else if (names(own) !== names(text) && !(/_(zero|one|two)$/.test(key) && names(own) === names(text.replace("{count}", "")))) say(`${key} has other names in braces: "${own}"`);
    }
    for (const key of Object.keys(texts)) if (!expected.has(key)) say(`${key} is not used`);
  }
}
if (problems) console.log(`${problems} problems`);
process.exit(problems ? 1 : 0);
