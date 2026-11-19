"use client";

import { useState } from "react";
import type { WordView } from "@/lib/types";

interface Props {
  words: WordView[];
  /** Lookups allowed (while translating or reading). */
  onGloss?: (i: number) => void;
  onParse?: (i: number) => void;
  onUnsure?: (i: number) => void;
  /** Words to underline as mistaken. */
  errors?: Set<number>;
  /** A word to pick out (the subject of a question, or the part to translate again). */
  focus?: Set<number>;
  /** When set, tapping a word toggles it in this set instead of opening it. */
  picked?: Set<number>;
  onPick?: (i: number) => void;
  small?: boolean;
  busy?: boolean;
  /** Hide meanings even where the server sent them (while a form is being asked about). */
  sealed?: boolean;
  /** Enlarge the first letter, as at the head of a manuscript paragraph. */
  versal?: boolean;
}

/**
 * A line of Latin whose words can be tapped. The chosen word's details appear in a strip
 * below the line, which works the same with a mouse and a thumb.
 */
export function Latin({ words, onGloss, onParse, onUnsure, errors, focus, picked, onPick, small, busy, sealed, versal }: Props) {
  const [open, setOpen] = useState<number | null>(null);
  const interactive = Boolean(onGloss || onPick) || words.some((w) => w.gloss);
  const w = open !== null ? words[open] : null;

  return (
    <div>
      <p className={`${small ? "latin-sm" : "latin"} ${versal ? "versal" : ""}`} lang="la">
        {words.map((word, i) => (
          <span key={i}>
            <span
              className="word"
              role={interactive ? "button" : undefined}
              tabIndex={interactive ? 0 : undefined}
              data-open={open === i && !onPick}
              data-glossed={word.glossed && !picked}
              data-unsure={word.unsure || picked?.has(i)}
              data-error={errors?.has(i)}
              data-focus={focus?.has(i)}
              data-static={!interactive}
              onClick={() => {
                if (!interactive) return;
                if (onPick) return onPick(i);
                setOpen(open === i ? null : i);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  (e.currentTarget as HTMLElement).click();
                }
              }}
            >
              {word.form}
            </span>
            {word.glue ? "" : " "}
          </span>
        ))}
      </p>

      {w && open !== null && !onPick && (
        <div className="inset rise mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 px-3.5 py-2.5" aria-live="polite">
          <span className="serif text-[19px] italic" lang="la">{w.form}</span>
          {!sealed && w.gloss !== null ? (
            <span className="min-w-0 flex-1 text-[13.5px]">
              <span className="serif text-[16px]">{w.lemma}</span>
              <span className="text-muted"> — {w.gloss || "no gloss recorded"}</span>
              {w.parse && <span className="mt-0.5 block text-[12.5px] text-muted">{w.parse}</span>}
            </span>
          ) : (
            <span className="flex-1 text-[13px] text-faint">{onGloss ? "Look it up, or mark it and carry on." : ""}</span>
          )}
          {onGloss && (
            <span className="flex flex-wrap gap-1.5">
              {w.gloss === null && (
                <button className="btn btn-sm" disabled={busy} onClick={() => onGloss(open)}>
                  Meaning
                </button>
              )}
              {w.parse === null && onParse && (
                <button className="btn btn-sm" disabled={busy} onClick={() => onParse(open)}>
                  Parse
                </button>
              )}
              <button
                className="btn btn-sm btn-quiet"
                onClick={() => window.dispatchEvent(new CustomEvent("lingua:tutor", { detail: { question: `What is “${w.form}” doing in this sentence?` } }))}
              >
                Ask tutor
              </button>
              {onUnsure && w.gloss === null && (
                <button className="btn btn-sm" disabled={busy} onClick={() => onUnsure(open)} aria-pressed={w.unsure}>
                  {w.unsure ? "Marked unsure" : "Not sure"}
                </button>
              )}
            </span>
          )}
        </div>
      )}
    </div>
  );
}

/** Every word with its dictionary form, meaning and parse. */
export function WordTable({ words }: { words: WordView[] }) {
  return (
    <div className="inset divide-y divide-line overflow-hidden">
      {words.map((w, i) => (
        <div key={i} className="grid grid-cols-[minmax(0,7.5rem)_minmax(0,1fr)] gap-x-4 px-3.5 py-2 sm:grid-cols-[9rem_minmax(0,1fr)]">
          <span className="serif text-[17px] italic">{w.form}</span>
          <span className="min-w-0 text-[13.5px]">
            <span className="serif text-[15.5px]">{w.lemma}</span>
            <span className="text-muted"> — {w.gloss || "no gloss recorded"}</span>
            <span className="block text-[12px] text-faint">{w.parse}</span>
          </span>
        </div>
      ))}
    </div>
  );
}
