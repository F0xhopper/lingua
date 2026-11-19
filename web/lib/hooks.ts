"use client";

import { useSyncExternalStore } from "react";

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
