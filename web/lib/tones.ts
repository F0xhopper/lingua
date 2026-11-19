/** The colour that stands for each part of the app. */
export const TONE = {
  practise: "var(--primary)",
  read: "var(--sky)",
  drill: "var(--lilac)",
  review: "var(--butter)",
  words: "var(--peri)",
  compose: "var(--peach)",
} as const;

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
  if (mode === "compose") return TONE.compose;
  return TONE.practise;
}
