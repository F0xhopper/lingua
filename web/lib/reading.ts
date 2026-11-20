/** How the learner likes the Latin set: the face, its size, the space between lines, and its weight. */
export interface ReadingPrefs {
  font: "garamond" | "lora" | "sans";
  size: "s" | "m" | "l" | "xl";
  spacing: "tight" | "normal" | "loose";
  weight: "regular" | "medium";
  /** Commas, stops and a capital at the head of each sentence, as a modern edition prints them. */
  punctuation: "on" | "off";
  /** Long vowels marked on dictionary forms. */
  macrons: "on" | "off";
  /** A button to hear a sentence read aloud. */
  audio: "on" | "off";
}

export const READING_DEFAULT: ReadingPrefs = { font: "garamond", size: "m", spacing: "normal", weight: "regular", punctuation: "on", macrons: "off", audio: "off" };
export const READING_KEY = "lingua-reading";
export const READING_EVENT = "lingua:reading";

/**
 * The faces on offer. `adjust` evens out their apparent size: at the same number of pixels
 * a sans looks larger than Garamond, so it is set a little smaller.
 */
export const FONTS: Record<ReadingPrefs["font"], { label: string; family: string; adjust: number }> = {
  garamond: { label: "Garamond", family: 'var(--font-garamond), "Iowan Old Style", Georgia, serif', adjust: 1 },
  lora: { label: "Lora", family: 'var(--font-lora), Georgia, serif', adjust: 0.9 },
  sans: { label: "Sans", family: "var(--font-manrope), ui-sans-serif, system-ui, sans-serif", adjust: 0.86 },
};
export const SIZES: Record<ReadingPrefs["size"], { label: string; scale: number }> = {
  s: { label: "Small", scale: 0.9 },
  m: { label: "Medium", scale: 1 },
  l: { label: "Large", scale: 1.15 },
  xl: { label: "Largest", scale: 1.32 },
};
export const SPACINGS: Record<ReadingPrefs["spacing"], { label: string; leading: number }> = {
  tight: { label: "Close", leading: 1.36 },
  normal: { label: "Normal", leading: 1.5 },
  loose: { label: "Open", leading: 1.78 },
};
export const WEIGHTS: Record<ReadingPrefs["weight"], { label: string; weight: number }> = {
  regular: { label: "Regular", weight: 400 },
  medium: { label: "Medium", weight: 500 },
};

export const SWITCH: Record<"on" | "off", { label: string }> = { on: { label: "On" }, off: { label: "Off" } };

/** Whatever was stored, made into valid preferences: an unknown choice becomes the default. */
export function parseReading(raw: unknown): ReadingPrefs {
  const r = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const pick = <K extends keyof ReadingPrefs>(key: K, table: Record<string, unknown>): ReadingPrefs[K] =>
    (typeof r[key] === "string" && Object.hasOwn(table, r[key]) ? r[key] : READING_DEFAULT[key]) as ReadingPrefs[K];
  return {
    font: pick("font", FONTS),
    size: pick("size", SIZES),
    spacing: pick("spacing", SPACINGS),
    weight: pick("weight", WEIGHTS),
    punctuation: pick("punctuation", SWITCH),
    macrons: pick("macrons", SWITCH),
    audio: pick("audio", SWITCH),
  };
}

/** The CSS variables that set the Latin for these preferences. */
export function readingVars(p: ReadingPrefs): Record<string, string> {
  return {
    "--reading-font": FONTS[p.font].family,
    "--reading-scale": String(Math.round(SIZES[p.size].scale * FONTS[p.font].adjust * 1000) / 1000),
    "--reading-leading": String(SPACINGS[p.spacing].leading),
    "--reading-weight": String(WEIGHTS[p.weight].weight),
  };
}

/** What is stored on this device, or the default. Safe to call on the server. */
export function storedReading(): ReadingPrefs {
  try {
    return parseReading(JSON.parse(localStorage.getItem(READING_KEY) ?? "null"));
  } catch {
    return READING_DEFAULT;
  }
}

/** Set the Latin this way now, and remember it on this device. */
export function applyReading(p: ReadingPrefs) {
  for (const [name, value] of Object.entries(readingVars(p))) document.documentElement.style.setProperty(name, value);
  try {
    localStorage.setItem(READING_KEY, JSON.stringify(p));
  } catch {}
  window.dispatchEvent(new Event(READING_EVENT));
}

/**
 * Run before the page paints, so the Latin never appears in one size and then jumps to
 * another. It is the same calculation as `readingVars`, written out for an inline script.
 */
export const readingScript = `try{var h=function(o,k){return typeof k==="string"&&Object.prototype.hasOwnProperty.call(o,k)},p=JSON.parse(localStorage.getItem(${JSON.stringify(READING_KEY)})||"null")||{},F=${JSON.stringify(
  Object.fromEntries(Object.entries(FONTS).map(([k, v]) => [k, [v.family, v.adjust]])),
)},S=${JSON.stringify(Object.fromEntries(Object.entries(SIZES).map(([k, v]) => [k, v.scale])))},L=${JSON.stringify(
  Object.fromEntries(Object.entries(SPACINGS).map(([k, v]) => [k, v.leading])),
)},W=${JSON.stringify(Object.fromEntries(Object.entries(WEIGHTS).map(([k, v]) => [k, v.weight])))},f=h(F,p.font)?F[p.font]:F.garamond,s=document.documentElement.style;s.setProperty("--reading-font",f[0]);s.setProperty("--reading-scale",String(Math.round((h(S,p.size)?S[p.size]:1)*f[1]*1000)/1000));s.setProperty("--reading-leading",String(h(L,p.spacing)?L[p.spacing]:L.normal));s.setProperty("--reading-weight",String(h(W,p.weight)?W[p.weight]:W.regular))}catch(e){}`;
