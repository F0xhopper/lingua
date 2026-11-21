/** "today", "tomorrow", "in 5 days", "3 days ago" for a Unix time relative to now. */
export function relativeDay(ts: number, now: number): string {
  const days = Math.round((ts - now) / 86_400);
  if (ts <= now) {
    const ago = Math.floor((now - ts) / 86_400);
    return ago === 0 ? "due now" : `due ${ago} day${ago === 1 ? "" : "s"} ago`;
  }
  if (days <= 1) return "tomorrow";
  if (days < 60) return `in ${days} days`;
  return `in ${Math.round(days / 30)} months`;
}

export function percent(x: number): string {
  return `${Math.round(x * 100)}%`;
}

export function plural(n: number, word: string): string {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

/** Where a level stands, in a few words: "62% of the way to Gradus IV", or what it is waiting on. */
export function toNext(c: { next: string | null; progress: number; held: boolean }): string {
  if (!c.next) return "the top of the scale";
  if (c.held) return `ready for ${c.next} but for what it still asks`;
  return `${Math.round(c.progress * 100)}% of the way to ${c.next}`;
}
