import english from "../i18n/en.json";

type Messages = Record<string, string>;
export type Key = keyof typeof english;
/** The part of a key before `_one` and `_other`. */
export type CountKey = Key extends infer K ? (K extends `${infer Base}_other` ? Base : never) : never;

/** Languages the app is translated into, in their own names. */
export const LANGUAGES: Record<string, string> = {
  en: "English",
  es: "Español",
  pt: "Português",
  fr: "Français",
  de: "Deutsch",
  it: "Italiano",
  nl: "Nederlands",
  pl: "Polski",
  cs: "Čeština",
  ro: "Română",
  sv: "Svenska",
  tr: "Türkçe",
  ru: "Русский",
  uk: "Українська",
  ar: "العربية",
  fa: "فارسی",
  hi: "हिन्दी",
  bn: "বাংলা",
  id: "Bahasa Indonesia",
  vi: "Tiếng Việt",
  th: "ไทย",
  ja: "日本語",
  ko: "한국어",
  "zh-Hans": "简体中文",
  "zh-Hant": "繁體中文",
};

const RIGHT_TO_LEFT = new Set(["ar", "fa", "he", "ur"]);
const files = import.meta.glob<{ default: Messages }>(["../i18n/*.json", "!../i18n/en.json"]);

const current = $state({ code: "en", locale: navigator.language || "en", messages: english as Messages });

/** The best match for the system's languages. */
export function systemLanguage(): string {
  for (const wanted of navigator.languages) {
    const [language, ...rest] = wanted.split("-");
    if (language === "zh") {
      const code = /hant|tw|hk|mo/i.test(rest.join("-")) ? "zh-Hant" : "zh-Hans";
      if (code in LANGUAGES) return code;
    }
    if (language in LANGUAGES) return language;
  }
  return "en";
}

export async function setLanguage(code: string | null) {
  const wanted = code && code in LANGUAGES ? code : systemLanguage();
  const load = files[`../i18n/${wanted}.json`] as (typeof files)[string] | undefined;
  // English fills any gap, so a missing translation never shows a raw key.
  current.messages = load ? { ...english, ...(await load()).default } : english;
  current.code = load ? wanted : "en";
  // Dates in the form of the user's region, if it speaks the language of the window.
  current.locale = navigator.languages.find((one) => one.split("-")[0] === current.code.split("-")[0]) ?? current.code;
  document.documentElement.lang = current.code;
  document.documentElement.dir = RIGHT_TO_LEFT.has(current.code) ? "rtl" : "ltr";
}

export const language = () => current.code;
export const locale = () => current.locale;

type Values = Record<string, string | number>;

function fill(template: string, values?: Values): string {
  if (!values) return template;
  return template.replace(/\{(\w+)\}/g, (whole, name) => (name in values ? String(values[name]) : whole));
}

export function t(key: Key, values?: Values): string {
  return fill(current.messages[key] ?? key, values);
}

/** Picks `key_one`, `key_few`, `key_many` or `key_other` by the language's own plural rules. */
export function tn(key: CountKey, count: number, values?: Values): string {
  const rule = new Intl.PluralRules(current.code).select(count);
  const template = current.messages[`${key}_${rule}`] ?? current.messages[`${key}_other`] ?? key;
  return fill(template, { count: number(count), ...values });
}

/** A text that may not exist, for names that come from the Rust side. */
export function maybe(key: string, fallback: string): string {
  return current.messages[key] ?? fallback;
}

export function number(value: number, digits = 0): string {
  return new Intl.NumberFormat(current.locale, { maximumFractionDigits: digits }).format(value);
}
