import type { CSSProperties } from "react";

/** The colour that stands for each part of the app. */
export const TONE = {
  practise: "var(--ochre)",
  read: "var(--azure)",
  drill: "var(--mauve)",
  review: "var(--clay)",
  words: "var(--sage)",
  compose: "var(--olive)",
} as const;

/**
 * The style that gives an element its colour: `--tone` for fills, and `--tone-line` for lines,
 * icons and letters, which the light theme draws in a darker shade of the same colour.
 */
export function toneVars(tone: string): CSSProperties {
  const line = tone === "var(--primary)" ? "var(--accent)" : tone.replace(/^var\(--(clay|azure|mauve|ochre|sage|olive|vellum)\)$/, "var(--$1-line)");
  return { "--tone": tone, "--tone-line": line } as CSSProperties;
}

/** The colour for a step of today's plan. */
export function stepTone(kind: string): string {
  if (kind === "review") return TONE.review;
  if (kind === "drill") return TONE.drill;
  if (kind === "read" || kind === "reread") return TONE.read;
  return TONE.practise;
}

/** The colour for a session, from its mode. */
export function modeTone(mode: string): string {
  if (mode === "review") return TONE.review;
  if (mode === "drill" || mode === "contrast" || mode === "warmup") return TONE.drill;
  if (mode === "readthrough" || mode === "passage") return TONE.read;
  if (mode === "compose" || mode === "write") return TONE.compose;
  return TONE.practise;
}
