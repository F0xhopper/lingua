/**
 * Sentences on the page carry their citation (`data-cite="John 1:8"`), so anything that
 * names a verse can take the reader to it.
 */
export function findCited(citation: string): HTMLElement | null {
  if (typeof document === "undefined") return null;
  return document.querySelector<HTMLElement>(`[data-cite="${CSS.escape(citation)}"]`);
}

/** Bring an element into view and pulse a ring around it once. */
export function flash(el: HTMLElement) {
  const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  el.scrollIntoView({ behavior: still ? "auto" : "smooth", block: "center" });
  // Removing and re-adding the class restarts the animation if it is already running.
  el.classList.remove("flash");
  void el.offsetWidth;
  el.classList.add("flash");
  window.setTimeout(() => el.classList.remove("flash"), 2200);
}

/** The sentences of the passage or exercise on screen, in reading order. */
export function citedOnPage(): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>("#main [data-cite]"));
}
