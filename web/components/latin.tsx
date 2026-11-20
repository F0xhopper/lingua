"use client";

import { useEffect, useState } from "react";
import { Square, Volume2 } from "lucide-react";
import { useReading } from "@/lib/hooks";
import { speak, stopSpeaking } from "@/lib/speak";
import { useTutor } from "@/lib/tutor";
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
  /** Mark the words whose meanings were given before the reading. */
  given?: boolean;
  /** The text that stands before and after on the page, in grey: for the setting, not to be translated. */
  lead?: WordView[];
  trail?: WordView[];
}

/** The sentence as plain text: the words, joined as they are written. */
export function plainText(words: WordView[]): string {
  return words
    .map((w) => w.form + (w.glue ? "" : " "))
    .join("")
    .trim();
}

/** The dictionary form to show: with its long vowels marked when the reader asked for that. */
export function headword(w: { lemma: string | null; long?: string | null }, macrons: boolean): string {
  return (macrons && w.long) || w.lemma || "";
}

/** A button that reads a sentence aloud, and stops it when pressed again. */
export function Listen({ text, className = "" }: { text: string; className?: string }) {
  const { say } = useTutor();
  const [playing, setPlaying] = useState(false);
  // Leaving the page stops the voice.
  useEffect(() => () => stopSpeaking(), []);
  return (
    <button
      className={`btn btn-sm btn-quiet !h-8 !px-2.5 ${className}`}
      aria-pressed={playing}
      aria-label={playing ? "Stop reading aloud" : "Listen to this sentence"}
      title="Read aloud, in the Church's pronunciation"
      onClick={() => {
        if (playing) {
          stopSpeaking();
          return setPlaying(false);
        }
        if (speak(text, () => setPlaying(false))) setPlaying(true);
        else say("This device has no voice that can read Latin aloud. An Italian voice, installed in its settings, will do.");
      }}
    >
      {playing ? <Square size={13} /> : <Volume2 size={15} />}
      <span className="text-[12.5px]">{playing ? "Stop" : "Listen"}</span>
    </button>
  );
}

/**
 * A line of Latin whose words can be tapped. The chosen word's details appear in a strip
 * below the line, which works the same with a mouse and a thumb.
 */
export function Latin({ words, onGloss, onParse, onUnsure, errors, focus, picked, onPick, small, busy, sealed, versal, given, lead = [], trail = [] }: Props) {
  const [open, setOpen] = useState<number | null>(null);
  // A word of the surrounding text that has been opened: counted through the lead, then the trail.
  const [around, setAround] = useState<number | null>(null);
  const outside = around === null ? null : around < lead.length ? lead[around] : (trail[around - lead.length] ?? null);
  const capital = (list: WordView[], i: number, form: string) =>
    marks && (i === 0 || /[.?!]$/.test(list[i - 1].after ?? "")) ? form.charAt(0).toUpperCase() + form.slice(1) : form;
  const grey = (list: WordView[], offset: number) =>
    list.map((word, i) => (
      <span key={`a${offset + i}`}>
        <span
          className="word"
          role="button"
          tabIndex={0}
          data-around="true"
          data-open={around === offset + i}
          onClick={() => {
            setOpen(null);
            setAround(around === offset + i ? null : offset + i);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              (e.currentTarget as HTMLElement).click();
            }
          }}
        >
          {capital(list, i, word.form)}
        </span>
        {marks && word.after}
        {word.glue ? "" : " "}
      </span>
    ));
  const { reading } = useReading();
  const interactive = Boolean(onGloss || onPick) || words.some((w) => w.gloss);
  const w = open !== null ? words[open] : null;
  const marks = reading.punctuation === "on";
  const macrons = reading.macrons === "on";

  return (
    <div>
      <p className={`${small ? "latin-sm" : "latin"} ${versal && lead.length === 0 ? "versal" : ""}`} lang="la">
        {grey(lead, 0)}
        {words.map((word, i) => (
          <span key={i}>
            <span
              className="word"
              role={interactive ? "button" : undefined}
              tabIndex={interactive ? 0 : undefined}
              data-open={open === i && !onPick}
              data-glossed={word.glossed && !picked}
              data-given={given && word.new && !word.glossed}
              data-unsure={word.unsure || picked?.has(i)}
              data-error={errors?.has(i)}
              data-focus={focus?.has(i)}
              data-static={!interactive}
              onClick={() => {
                if (!interactive) return;
                if (onPick) return onPick(i);
                setAround(null);
                setOpen(open === i ? null : i);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  (e.currentTarget as HTMLElement).click();
                }
              }}
            >
              {/* A sentence begins with a capital, as printed editions have it. */}
              {capital(words, i, word.form)}
            </span>
            {marks && word.after}
            {word.glue ? "" : " "}
          </span>
        ))}
        {trail.length > 0 && " "}
        {grey(trail, lead.length)}
      </p>
      {reading.audio === "on" && words.length > 0 && <Listen text={plainText(words)} className="mt-1 -ml-2.5" />}

      {outside && (
        <div className="inset rise mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 px-3.5 py-2.5" aria-live="polite">
          <span className="serif text-[19px] italic" lang="la">{outside.form}</span>
          <span className="min-w-0 flex-1 text-[13.5px]">
            <span className="serif text-[16px]" lang="la">{headword(outside, macrons)}</span>
            <span className="text-muted"> — {outside.gloss || "no gloss recorded"}</span>
            <span className="mt-0.5 block text-[12.5px] text-muted">{outside.parse}</span>
          </span>
          <span className="w-full text-[12px] text-faint sm:w-auto">Not part of what you translate</span>
        </div>
      )}

      {w && open !== null && !onPick && (
        <div className="inset rise mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 px-3.5 py-2.5" aria-live="polite">
          <span className="serif text-[19px] italic" lang="la">{w.form}</span>
          {!sealed && (w.gloss !== null || w.parse !== null) ? (
            <span className="min-w-0 flex-1 text-[13.5px]">
              {/* A parse can be asked for on its own: the meaning then stays closed. */}
              {w.gloss !== null && (
                <>
                  <span className="serif text-[16px]" lang="la">{headword(w, macrons)}</span>
                  <span className="text-muted"> — {w.gloss || "no gloss recorded"}</span>
                </>
              )}
              {w.parse && <span className={`${w.gloss !== null ? "mt-0.5 block text-[12.5px]" : ""} text-muted`}>{w.parse}</span>}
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
  const { reading } = useReading();
  const macrons = reading.macrons === "on";
  return (
    <div className="inset divide-y divide-line overflow-hidden">
      {words.map((w, i) => (
        <div key={i} className="grid grid-cols-[minmax(0,7.5rem)_minmax(0,1fr)] gap-x-4 px-3.5 py-2 sm:grid-cols-[9rem_minmax(0,1fr)]">
          <span className="serif text-[17px] italic">{w.form}</span>
          <span className="min-w-0 text-[13.5px]">
            <span className="serif text-[15.5px]" lang="la">{headword(w, macrons)}</span>
            <span className="text-muted"> — {w.gloss || "no gloss recorded"}</span>
            <span className="block text-[12px] text-faint">{w.parse}</span>
          </span>
        </div>
      ))}
    </div>
  );
}
