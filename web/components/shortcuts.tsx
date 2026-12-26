"use client";

import { useEffect, useRef } from "react";
import { X } from "lucide-react";

const GROUPS: { title: string; keys: { keys: string[]; then?: string[]; does: string }[] }[] = [
  {
    title: "Anywhere",
    keys: [
      { keys: ["?"], does: "Show this list" },
      { keys: ["/"], does: "Search and commands (also ⌘K or Ctrl K)" },
      { keys: ["T"], does: "Open or close the Latin tutor" },
      { keys: ["Esc"], does: "Close whatever is open" },
    ],
  },
  {
    title: "Go to",
    keys: [
      { keys: ["G"], then: ["T"], does: "Today" },
      { keys: ["G"], then: ["R"], does: "Read" },
      { keys: ["G"], then: ["D"], does: "Practise: translate, review and drill" },
      { keys: ["G"], then: ["W"], does: "Words" },
      { keys: ["G"], then: ["G"], does: "Grammar" },
      { keys: ["G"], then: ["A"], does: "Tutor: ask, on a page of its own" },
      { keys: ["G"], then: ["P"], does: "Progress" },
      { keys: ["G"], then: ["S"], does: "Settings" },
    ],
  },
  {
    title: "While reading or translating",
    keys: [
      { keys: ["]"], does: "Next sentence of the text on screen" },
      { keys: ["["], does: "Previous sentence" },
      { keys: ["Alt"], does: "Hold and point at a word to look it up (on a phone, rest a finger on it)" },
      { keys: ["Enter"], does: "Continue, or send what you have typed" },
      { keys: ["Shift", "Enter"], does: "A new line in your answer" },
    ],
  },
];

/** The keyboard shortcuts, listed. Opened with the ? key. */
export function Shortcuts({ onClose }: { onClose: () => void }) {
  const close = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    close.current?.focus();
    return () => before?.focus?.();
  }, []);
  return (
    <div className="scrim !items-center !pt-4" role="presentation" onClick={onClose}>
      <div
        className="palette !max-h-[84vh] !w-[min(520px,100%)] overflow-y-auto p-6"
        role="dialog"
        aria-modal
        aria-labelledby="shortcuts-title"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => {
          // The dialog holds one control, so Tab stays on it.
          if (e.key === "Tab") e.preventDefault();
          if (e.key === "Escape") {
            e.stopPropagation();
            onClose();
          }
        }}
      >
        <div className="flex items-center justify-between gap-3">
          <h2 id="shortcuts-title" className="text-[17px] font-bold">
            Keyboard shortcuts
          </h2>
          <button ref={close} className="btn btn-icon btn-quiet" onClick={onClose} aria-label="Close the shortcuts">
            <X size={18} />
          </button>
        </div>
        {GROUPS.map((g) => (
          <section key={g.title} className="mt-5">
            <h3 className="label mb-1.5">{g.title}</h3>
            <dl>
              {g.keys.map((k) => (
                <div key={k.does} className="flex items-center justify-between gap-4 border-t border-line py-2 first:border-t-0">
                  <dd className="text-[14px]">{k.does}</dd>
                  <dt className="flex flex-none items-center gap-1 text-[12px] text-muted">
                    {k.keys.map((x) => (
                      <kbd key={x} className="kbd">
                        {x}
                      </kbd>
                    ))}
                    {k.then && (
                      <>
                        then
                        {k.then.map((x) => (
                          <kbd key={x} className="kbd">
                            {x}
                          </kbd>
                        ))}
                      </>
                    )}
                  </dt>
                </div>
              ))}
            </dl>
          </section>
        ))}
      </div>
    </div>
  );
}
