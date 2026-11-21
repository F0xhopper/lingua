"use client";

import { useEffect, useRef, useSyncExternalStore } from "react";
import { applyReading, READING_DEFAULT, READING_EVENT, READING_KEY, storedReading, type ReadingPrefs } from "@/lib/reading";

const never = () => () => {};

/** False on the server and during hydration, true afterwards. For values only the browser knows. */
export function useHydrated(): boolean {
  return useSyncExternalStore(never, () => true, () => false);
}

function watchTheme(onChange: () => void) {
  const o = new MutationObserver(onChange);
  o.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  return () => o.disconnect();
}

/** The current theme, read from the document so it matches what was applied before paint. */
export function useTheme(): { theme: "dark" | "light"; toggle: () => void } {
  const theme = useSyncExternalStore<"dark" | "light">(
    watchTheme,
    () => (document.documentElement.dataset.theme === "light" ? "light" : "dark"),
    () => "dark",
  );
  const toggle = () => {
    const next = theme === "dark" ? "light" : "dark";
    document.documentElement.dataset.theme = next;
    try {
      localStorage.setItem("lingua-theme", next);
    } catch {}
  };
  return { theme, toggle };
}

/**
 * Leave the app's client state behind and load a page afresh. Used after signing out or
 * erasing progress, where nothing held in memory should survive.
 */
export function reloadTo(path: string) {
  window.location.assign(path);
}

function watchReading(onChange: () => void) {
  window.addEventListener(READING_EVENT, onChange);
  window.addEventListener("storage", onChange);
  return () => {
    window.removeEventListener(READING_EVENT, onChange);
    window.removeEventListener("storage", onChange);
  };
}

// The snapshot must be the same object until the stored value changes.
let readingRaw: string | null | undefined;
let readingNow: ReadingPrefs = READING_DEFAULT;
function readingSnapshot(): ReadingPrefs {
  let raw: string | null = null;
  try {
    raw = localStorage.getItem(READING_KEY);
  } catch {}
  if (raw !== readingRaw) {
    readingRaw = raw;
    readingNow = storedReading();
  }
  return readingNow;
}

/** How the Latin is set on this device, and a way to change it at once. */
export function useReading(): { reading: ReadingPrefs; setReading: (p: ReadingPrefs) => void } {
  const reading = useSyncExternalStore(watchReading, readingSnapshot, () => READING_DEFAULT);
  return { reading, setReading: applyReading };
}

/** Run `fn` when Enter is pressed outside a text field. */
export function useEnter(fn: (() => void) | null) {
  const ref = useRef(fn);
  useEffect(() => {
    ref.current = fn;
  });
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (e.key !== "Enter" || e.metaKey || e.ctrlKey || !ref.current) return;
      // Anything that takes Enter itself keeps it: fields, buttons, links and the Latin words.
      if (t && (t.tagName === "TEXTAREA" || t.tagName === "INPUT" || t.tagName === "BUTTON" || t.tagName === "A" || t.getAttribute("role") === "button")) return;
      e.preventDefault();
      ref.current();
    };
    window.addEventListener("keydown", on);
    return () => window.removeEventListener("keydown", on);
  }, []);
}
