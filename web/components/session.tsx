"use client";

import Link from "next/link";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ArrowRight, Check, X } from "lucide-react";
import { Guide } from "@/components/guide";
import { headword, Latin, WordTable } from "@/components/latin";
import { Pilcrow } from "@/components/ornaments";
import { Card, CountUp, Key, Meter, Working } from "@/components/ui";
import { percent, plural } from "@/lib/format";
import { useReading } from "@/lib/hooks";
import { modeTone, toneVars } from "@/lib/tones";
import { useTutor } from "@/lib/tutor";
import type { SessionView } from "@/lib/types";

const VERDICT: Record<string, string> = { correct: "Understood", minor_errors: "Nearly there", major_errors: "Partly understood", wrong: "Not yet" };
const RATINGS = [
  { label: "Lost", hint: "I could not follow it" },
  { label: "Partly", hint: "The gist, with real gaps" },
  { label: "Mostly", hint: "One slip or doubt" },
  { label: "Fully", hint: "I read it correctly" },
];

/** The same four answers, as they read for Latin the learner wrote. */
const WRITTEN = [
  { label: "Lost", hint: "I could not write it" },
  { label: "Partly", hint: "Several forms wrong" },
  { label: "Mostly", hint: "One slip in an ending" },
  { label: "Fully", hint: "The same, or as good" },
];

/** Run `fn` when Enter is pressed outside a text field. */
function useEnter(fn: (() => void) | null) {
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

function Field({ placeholder, onSubmit, disabled, button, autoFocus = true, latin = false }: { placeholder: string; onSubmit: (text: string) => void; disabled?: boolean; button: string; autoFocus?: boolean; latin?: boolean }) {
  const [text, setText] = useState("");
  const send = () => {
    if (text.trim() && !disabled) onSubmit(text.trim());
  };
  return (
    <div>
      <textarea
        className="field"
        rows={3}
        placeholder={placeholder}
        value={text}
        autoFocus={autoFocus}
        maxLength={1200}
        // Latin typed by the learner is left alone: no correcting it into English words.
        lang={latin ? "la" : undefined}
        autoCapitalize={latin ? "none" : undefined}
        autoCorrect={latin ? "off" : undefined}
        spellCheck={latin ? false : undefined}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            send();
          }
        }}
        aria-label={placeholder}
      />
      <div className="mt-2.5 flex items-center justify-between gap-3">
        <span className="hidden text-[12px] text-faint sm:inline">
          <span className="kbd">Enter</span> to send · <span className="kbd">Shift</span> <span className="kbd">Enter</span> for a new line
        </span>
        <button className="btn btn-primary ml-auto" onClick={send} disabled={disabled || !text.trim()}>
          {button}
        </button>
      </div>
    </div>
  );
}

/** Which sentence of the session is on screen. */
function position(s: SessionView): number {
  const fresh = ["card", "spot", "answering", "grading", "self_grade"].includes(s.phase) || (s.mode === "warmup" && s.phase === "probe");
  return Math.max(1, Math.min(s.target, fresh ? s.done + 1 : s.done));
}

function Citation({ s }: { s: SessionView }) {
  const ex = s.exercise;
  if (!ex) return null;
  return (
    <div className="leaf-head">
      <span className="label flex items-center gap-1.5">
        <Pilcrow size={11} style={{ color: "var(--tone-line)" }} /> {ex.citation}
      </span>
      {ex.source === "g" && <span className="chip">Written by the model · not Scripture</span>}
      {s.retry && <span className="chip">Second try · not counted</span>}
    </div>
  );
}

const WHOLE_VERSE = "This English is for the whole verse. Your sentence is the part in dark ink above; the grey Latin is the rest.";

/** Latin shown around the sentence for its setting, never to be translated. */
function Around({ label, lines, after }: { label: string; lines: string[]; after?: boolean }) {
  return (
    <div className={after ? "mt-3" : "mb-3"}>
      <div className="label mb-0.5">{label}</div>
      <p className="serif text-[16px] italic text-faint" lang="la">
        {lines.join(" · ")}
      </p>
    </div>
  );
}

export function Session({ s }: { s: SessionView }) {
  const { act, busy, view } = useTutor();
  const working = busy !== null;
  const ex = s.exercise;
  const [missed, setMissed] = useState<Set<number>>(new Set());
  const [typing, setTyping] = useState(false);
  const [everyWord, setEveryWord] = useState(false);
  const [asking, setAsking] = useState(false);

  const errors = useMemo(() => new Set((s.grade?.errors ?? []).flatMap((e) => e.token_indices)), [s.grade]);
  const { reading } = useReading();
  const write = s.mode === "write";
  const placing = s.mode === "placement";
  // The placement check is always read-and-rate: it is meant to take two minutes.
  const quick = placing || (view?.answer_mode === "quick" && !typing);
  // When writing Latin, the Latin is held back until there is an answer to compare it with.
  const hidden = write && (ex?.words.length ?? 0) === 0;
  // The sentence is only part of its verse: the rest is shown around it, in grey.
  const part = !write && !!ex?.verse;
  // The surrounding text runs on with the sentence as one paragraph, in grey.
  const around = !write && ((ex?.lead?.length ?? 0) > 0 || (ex?.trail?.length ?? 0) > 0);

  const primary: (() => void) | null = working
    ? null
    : s.phase === "card"
      ? () => act({ type: "card_continue" })
      : s.phase === "feedback" && !asking
        ? () => act({ type: "next" })
        : s.phase === "fix_done"
          ? () => act({ type: "fix_next" })
          : s.phase === "probe_done"
            ? () => act({ type: "probe_next" })
            : s.phase === "answering" && quick
              ? () => act({ type: "reveal" })
              : null;
  useEnter(primary);

  if (s.phase === "summary" && s.summary) return <Summary s={s} />;

  return (
    <div className="page rise" style={toneVars(modeTone(s.mode))}>
      <div className="mb-5 flex items-center gap-4">
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline justify-between gap-3">
            <span className="truncate text-[14px] font-semibold">{s.label}</span>
            <span className="label num flex-none">
              {position(s)} / {s.target}
            </span>
          </div>
          <div className="mt-2">
            <Meter value={s.done / Math.max(1, s.target)} />
          </div>
        </div>
        <button className="btn btn-sm btn-quiet" onClick={() => act({ type: "end" })} disabled={working}>
          End
        </button>
      </div>

      {s.phase === "answering" && !placing && !write && (
        <Guide id="sentence" title="How a sentence works">
          <ul>
            <li>Tap any word. <b>Meaning</b> and <b>Parse</b> show what it is; each costs a little of the score. A meaning also stores the word for review; a parse does not.</li>
            <li>A word that is new to you comes with its meaning, under the sentence, at no cost. It is stored to come back in a later sentence, unless it is too rare to be worth learning.</li>
            <li>A very short sentence is set together with the one beside it in the same verse, so that there is a whole thought to translate.</li>
            <li>The grey Latin around your sentence is where it stands on the page. It is there for the sense, not to be translated: tap any grey word for its meaning, free.</li>
            <li><b>Not sure</b> stores the word without showing it, at no cost.</li>
            <li>Then give the English. Afterwards every word opens freely, and what you missed is tied to the exact Latin words.</li>
          </ul>
        </Guide>
      )}
      {s.phase === "answering" && write && (
        <Guide id="write" title="Writing Latin">
          <ul>
            <li>Put the English into Latin. Word order is free, and any correct Latin counts, not only the Vulgate&rsquo;s wording.</li>
            <li>Capitals, punctuation and long marks do not matter.</li>
            <li>Stuck for vocabulary? <b>Show the words</b> lists the dictionary forms you need, for a small cost; the endings are still yours to find.</li>
          </ul>
        </Guide>
      )}
      {placing && s.phase === "answering" && s.done === 0 && (
        <p className="mb-5 max-w-[60ch] text-[13.5px] text-muted">
          Six short sentences. Read each, look at the translation, and say honestly how much you followed. They get harder or easier as you go, and where they settle is where you start. Nothing else is recorded.
        </p>
      )}

      {s.phase === "card" && s.card && (
        <Card left={s.card.intro ? "New in the next sentence" : "Before you begin"}>
          <div className="card-body">
            <h2 className="text-[24px] font-semibold leading-tight tracking-tight">{s.card.title}</h2>
            <p className="prose mt-2 max-w-[62ch] text-muted">{s.card.text}</p>
            {s.card.example && (
              <div className="leaf leaf-sm mt-5">
                <div className="label mb-1.5">{s.card.example.citation}</div>
                <p className="latin-sm" lang="la">
                  {s.card.example.latin}
                </p>
                <p className="mt-1 text-[13.5px] text-muted">{s.card.example.translation}</p>
              </div>
            )}
            <div className="mt-6 flex justify-end">
              <button className="btn btn-primary" onClick={() => act({ type: "card_continue" })} disabled={working}>
                {s.card.intro ? "Show the sentence" : "Begin"} <Key />
              </button>
            </div>
          </div>
        </Card>
      )}

      {ex && s.phase !== "card" && (
        <>
          <div className="leaf cited" data-cite={ex.citation}>
          <Citation s={s} />
          {/* A sentence saved before the surrounding text came as words still shows it the old way. */}
          {!around && part && ex.verse!.before.length > 0 && <Around label="Earlier in this verse" lines={ex.verse!.before} />}
          {!around && !part && ex.context && (s.phase === "answering" || s.phase === "spot") && <Around label="The sentence before" lines={[ex.context]} />}
          {(around || part || ex.context) && !write && (s.phase === "answering" || s.phase === "spot") && (
            <div className="label mb-1">{around ? (placing ? "Read the part in dark ink" : "Translate the part in dark ink") : placing ? "Read this" : "Translate this"}</div>
          )}

          {write && (
            <p className={hidden ? "text-[21px] font-medium leading-snug tracking-tight" : "mb-3 text-[14px] text-muted"}>
              {!hidden && <span className="label mr-2">English</span>}
              {ex.prompt}
            </p>
          )}
          {!hidden && write && <div className="label mb-1">The Vulgate has</div>}
          {!hidden && <Latin
            versal
            key={s.phase === "answering" || s.phase === "grading" ? "work" : s.phase}
            words={ex.words}
            busy={working}
            sealed={s.phase === "probe"}
            errors={s.phase === "feedback" || s.phase === "ask_waiting" ? errors : undefined}
            focus={
              s.phase === "probe" || s.phase === "probe_done"
                ? new Set(s.probe ? [s.probe.word] : [])
                : s.fix && !s.fix.whole
                  ? new Set(s.fix.tokens)
                  : undefined
            }
            picked={s.phase === "self_grade" && !write && !placing ? missed : undefined}
            onPick={
              s.phase === "self_grade" && !write && !placing
                ? (i) =>
                    setMissed((m) => {
                      const n = new Set(m);
                      if (!n.delete(i)) n.add(i);
                      return n;
                    })
                : undefined
            }
            given={s.phase === "answering"}
            lead={ex.lead}
            trail={ex.trail}
            onGloss={s.phase === "answering" && !placing ? (i) => act({ type: "gloss", word: i }) : undefined}
            onParse={s.phase === "answering" && !placing ? (i) => act({ type: "parse", word: i }) : undefined}
            onUnsure={s.phase === "answering" && !placing ? (i) => act({ type: "unsure", word: i }) : undefined}
          />}
          {!around && part && ex.verse!.after.length > 0 && <Around label="The verse goes on" lines={ex.verse!.after} after />}
          {ex.lead_english && (
            <p className="mt-3 text-[13px] text-muted">
              <span className="label mr-2">Before it, in English</span>
              {ex.lead_english}
            </p>
          )}
          {s.phase === "answering" && ex.given.length > 0 && (
            <div className="mt-4 border-t border-line pt-3" aria-label="New words in this sentence">
              <div className="label mb-1">{ex.given.length === 1 ? "New word" : "New words"}</div>
              <ul className="flex flex-wrap gap-x-6 gap-y-1 text-[13.5px]">
                {ex.given.map((w) => (
                  <li key={w.lemma}>
                    <span className="serif text-[16px] italic" lang="la">{headword(w, reading.macrons === "on")}</span>
                    <span className="text-muted"> — {w.gloss}</span>
                  </li>
                ))}
              </ul>
            </div>
          )}
          </div>

          <div className="mt-6 space-y-5">
            {s.note && (s.phase === "answering" || (write && s.phase === "feedback")) && (
              <p className="flex items-center gap-2 text-[13.5px] text-muted">
                {s.note.right ? <Check size={14} /> : <X size={14} />} {s.note.text}
              </p>
            )}

            {s.phase === "spot" && s.probe && (
              <Card left="Which is it?">
                <div className="card-body">
                  <p className="mb-4">{s.probe.question}</p>
                  <div className="grid gap-2 sm:grid-cols-2">
                    {s.probe.options.map((o, i) => (
                      <button key={o} className="btn btn-lg" disabled={working} onClick={() => act({ type: "spot", choice: i })}>
                        {o}
                      </button>
                    ))}
                  </div>
                </div>
              </Card>
            )}

            {s.phase === "answering" && (
              <div>
                {write && ex.bank && (
                  <div className="inset mb-4 px-4 py-3" aria-label="Words to use">
                    <div className="label mb-2">Words to use, in their dictionary forms</div>
                    <ul className="grid gap-x-6 gap-y-1 text-[13.5px] sm:grid-cols-2">
                      {ex.bank.map((b) => (
                        <li key={b.lemma}>
                          <span className="serif text-[16px] italic" lang="la">{headword(b, reading.macrons === "on")}</span>
                          <span className="text-muted"> — {b.gloss || "no gloss recorded"}</span>
                        </li>
                      ))}
                    </ul>
                  </div>
                )}
                {quick ? (
                  <div className="card card-body">
                    <p className="text-muted">
                      {placing
                        ? "Read it through once, as you would a line in a book."
                        : write
                          ? "Say it in Latin in your head, or write it on paper. Then compare it with the Vulgate."
                          : "Read it and translate it in your head, tapping any word you need. Then check yourself."}
                    </p>
                    <div className="mt-4 flex flex-wrap items-center gap-2">
                      <button className="btn btn-primary btn-lg" onClick={() => act({ type: "reveal" })} disabled={working}>
                        {write ? "Show the Latin" : "Show the translation"} <Key />
                      </button>
                      {!placing && (
                        <button className="btn btn-lg btn-quiet" onClick={() => setTyping(true)}>
                          Type it instead
                        </button>
                      )}
                    </div>
                  </div>
                ) : write ? (
                  <Field latin placeholder="Your Latin" button={view?.ai ? "Check" : "Compare"} disabled={working} onSubmit={(text) => act({ type: "answer", text })} />
                ) : (
                  <Field placeholder="Your translation" button={view?.ai ? "Check" : "Compare"} disabled={working} onSubmit={(text) => act({ type: "answer", text })} />
                )}
                <div className="mt-3 flex flex-wrap gap-1">
                  {write && !ex.bank && (
                    <button className="btn btn-sm btn-quiet" onClick={() => act({ type: "word_bank" })} disabled={working}>
                      Show the words
                    </button>
                  )}
                  <button className="btn btn-sm btn-quiet" onClick={() => act({ type: "give_up" })} disabled={working}>
                    {placing ? "I cannot read this one" : "Show answer"}
                  </button>
                  {!placing && (
                    <button className="btn btn-sm btn-quiet" onClick={() => act({ type: "skip" })} disabled={working}>
                      Skip
                    </button>
                  )}
                </div>
              </div>
            )}

            {s.phase === "grading" && (
              <div className="card card-body flex flex-wrap items-center justify-between gap-3">
                <div>
                  <Working>{write ? "The tutor is reading your Latin" : "The tutor is reading your translation"}</Working>
                  <p className="mt-2 text-[13.5px] text-muted">“{s.answer}”</p>
                </div>
                <button className="btn btn-sm" onClick={() => act({ type: "cancel_wait" })}>
                  Cancel
                </button>
              </div>
            )}

            {s.phase === "self_grade" && (
              <>
                {s.error && <p className="text-[13.5px] text-muted">{s.error}</p>}
                <Card left={write ? "Compare" : "Reference"} right={write ? "The Vulgate is above" : part ? "Douay-Rheims · the whole verse" : "Douay-Rheims"}>
                  <div className="card-body">
                    <p className="prose">{write ? "Any correct Latin for the English counts: a different order or a synonym is not a mistake. Check each ending against the Vulgate’s." : ex.reference}</p>
                    {part && <p className="mt-2 text-[13px] text-muted">{WHOLE_VERSE}</p>}
                    {s.answer && (
                      <p className="mt-3 border-t border-line pt-3 text-[13.5px] text-muted">
                        <span className="label mr-2">You wrote</span>
                        {s.answer}
                      </p>
                    )}
                  </div>
                </Card>
                <WordTable words={ex.words} />
                <div>
                  <p className="mb-1 font-medium">{write ? "How close was your Latin?" : "How well did you read it?"}</p>
                  <p className="mb-3 text-[13px] text-muted">
                    {write
                      ? "Be strict about endings: that is what this trains."
                      : placing
                        ? "Go by what you understood before the translation appeared."
                        : "Tap any words above that you did not know: they will come back for review."}
                    {missed.size > 0 && ` ${plural(missed.size, "word")} marked.`}
                  </p>
                  <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                    {(write ? WRITTEN : RATINGS).map((r, i) => (
                      <button key={r.label} className="btn !h-auto flex-col !gap-0.5 !rounded-2xl !py-3.5" disabled={working} onClick={() => act({ type: "rate", rating: i + 1, missed: [...missed] })}>
                        <span className="text-[15px] font-semibold">{r.label}</span>
                        <span className="text-[11.5px] font-normal text-muted">{r.hint}</span>
                      </button>
                    ))}
                  </div>
                </div>
              </>
            )}

            {(s.phase === "feedback" || s.phase === "ask_waiting") && (
              <Feedback s={s} everyWord={everyWord} setEveryWord={setEveryWord} asking={asking} setAsking={setAsking} />
            )}

            {(s.phase === "fix" || s.phase === "fix_done") && s.fix && (
              <Card left="Once more" right={`${s.fix.index + 1} of ${s.fix.count}`}>
                <div className="card-body">
                  <p className="text-muted">{s.fix.whole ? "Translate the whole sentence again, now that you have seen it." : "Translate just this part again:"}</p>
                  {!s.fix.whole && (
                    <p className="latin-sm mt-1" lang="la">
                      {s.fix.latin}
                    </p>
                  )}
                  <div className="mt-4">
                    {s.phase === "fix" ? (
                      <>
                        <Field placeholder="Your correction" button="Check" disabled={working} onSubmit={(text) => act({ type: "fix", text })} />
                        <button className="btn btn-sm btn-quiet mt-1" onClick={() => act({ type: "fix_skip" })} disabled={working}>
                          Skip corrections
                        </button>
                      </>
                    ) : (
                      <>
                        <div className="inset px-4 py-3">
                          <p className="flex items-center gap-2 font-medium">
                            {s.fix.judged && (s.fix.matched ? <Check size={15} /> : <X size={15} />)}
                            {!s.fix.judged ? "Compare it with the reference, which covers the whole verse:" : s.fix.matched ? "That is it." : "Not quite. Compare:"}
                          </p>
                          <p className="mt-2 text-[13.5px]">
                            <span className="label mr-2">You</span>
                            {s.fix.typed}
                          </p>
                          <p className="mt-1 text-[13.5px]">
                            <span className="label mr-2">{s.fix.judged ? "Should be" : "Reference"}</span>
                            {s.fix.expected}
                          </p>
                        </div>
                        <div className="mt-4 flex justify-end">
                          <button className="btn btn-primary" onClick={() => act({ type: "fix_next" })} disabled={working}>
                            Continue <Key />
                          </button>
                        </div>
                      </>
                    )}
                  </div>
                </div>
              </Card>
            )}

            {(s.phase === "probe" || s.phase === "probe_done") && s.probe && (
              <Card left="A quick check">
                <div className="card-body">
                  <p className="mb-4">{s.probe.question}</p>
                  <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
                    {s.probe.options.map((o, i) => {
                      const done = s.probe!.chosen !== null;
                      const right = done && i === s.probe!.correct;
                      const wrong = done && i === s.probe!.chosen && !right;
                      return (
                        <button
                          key={o}
                          className={`btn ${right ? "btn-primary" : ""} ${wrong ? "line-through opacity-60" : ""}`}
                          disabled={working || done}
                          style={done && !right && !wrong ? { opacity: 0.35 } : undefined}
                          onClick={() => act({ type: "probe", choice: i })}
                        >
                          {right && <Check size={14} />}
                          {wrong && <X size={14} />}
                          {o}
                        </button>
                      );
                    })}
                  </div>
                  <div className="mt-5 flex items-center justify-between gap-3">
                    <span className="text-[13.5px] text-muted">
                      {s.phase === "probe_done" && (s.probe.chosen === s.probe.correct ? "Right." : `It is ${s.probe.options[s.probe.correct ?? 0].toLowerCase()}.`)}
                    </span>
                    {s.phase === "probe" ? (
                      <button className="btn btn-sm btn-quiet" onClick={() => act({ type: "skip" })} disabled={working}>
                        Skip
                      </button>
                    ) : (
                      <button className="btn btn-primary" onClick={() => act({ type: "probe_next" })} disabled={working}>
                        Continue <Key />
                      </button>
                    )}
                  </div>
                </div>
              </Card>
            )}
          </div>
        </>
      )}
    </div>
  );
}

function Feedback({ s, everyWord, setEveryWord, asking, setAsking }: { s: SessionView; everyWord: boolean; setEveryWord: (b: boolean) => void; asking: boolean; setAsking: (b: boolean) => void }) {
  const { act, busy, view } = useTutor();
  const working = busy !== null;
  const ex = s.exercise!;
  const g = s.grade;
  const score = g ? g.score : s.self_score !== null ? Math.round(s.self_score * 100) : 0;
  const write = s.mode === "write";
  const heading = s.gave_up
    ? "Shown"
    : g
      ? write
        ? ({ correct: "Good Latin", minor_errors: "Nearly there", major_errors: "Partly right", wrong: "Not yet" }[g.verdict] ?? "Checked")
        : (VERDICT[g.verdict] ?? "Checked")
      : s.self_score !== null
        ? `You said: ${RATINGS[[0.1, 0.45, 0.75, 1].indexOf(s.self_score)]?.label.toLowerCase() ?? "rated"}`
        : "Checked";
  const showWords = everyWord || s.gave_up;

  return (
    <>
      <Card left={s.gave_up ? "The answer" : "Feedback"} right={g ? "Checked by the tutor" : "Self-rated"}>
        <div className="card-body">
          <div className="flex flex-wrap items-end gap-x-4 gap-y-1">
            {!s.gave_up && (
              <span className="text-[48px] font-semibold leading-[0.9] tracking-tight">
                <CountUp value={score} />
                <span className="text-[18px] font-normal text-faint"> / 100</span>
              </span>
            )}
            <span className="pb-1 font-medium">{heading}</span>
          </div>

          {g?.feedback && <p className="prose mt-4 max-w-[64ch]">{g.feedback}</p>}
          {g?.from_memory_suspected && <p className="mt-2 text-[13px] text-muted">This reads like a remembered English version in places. Follow the Latin word by word.</p>}

          <dl className="mt-4 space-y-2 border-t border-line pt-4 text-[14px]">
            {s.answer && (
              <div className="grid gap-x-4 sm:grid-cols-[6.5rem_1fr]">
                <dt className="label pt-1">You wrote</dt>
                <dd>{s.answer}</dd>
              </div>
            )}
            {g?.good_translation && (
              <div className="grid gap-x-4 sm:grid-cols-[6.5rem_1fr]">
                <dt className="label pt-1">{write ? "Corrected" : "Literally"}</dt>
                <dd lang={write ? "la" : undefined} className={write ? "serif text-[17px] italic" : undefined}>{g.good_translation}</dd>
              </div>
            )}
            {ex.reference && !write && (
              <div className="grid gap-x-4 sm:grid-cols-[6.5rem_1fr]">
                <dt className="label pt-1">{ex.verse ? "Whole verse" : "Reference"}</dt>
                <dd className="text-muted">
                  {ex.reference}
                  {ex.verse && <span className="mt-1 block text-[13px]">{WHOLE_VERSE}</span>}
                </dd>
              </div>
            )}
          </dl>

          {g && g.errors.length > 0 && (
            <ul className="mt-4 space-y-2">
              {g.errors.map((e, i) => (
                <li key={i} className="inset px-3.5 py-3">
                  <div className="flex flex-wrap items-baseline gap-x-3 gap-y-0.5">
                    <span className="serif text-[18px] italic" lang="la">
                      {e.latin}
                    </span>
                    <span className="chip">{e.kind}</span>
                  </div>
                  <p className="mt-1 text-[13.5px]">
                    <span className="text-muted line-through">{e.learner_wrote || "(left out)"}</span>
                    <ArrowRight size={12} className="mx-2 inline text-faint" />
                    <span className="font-medium">{e.should_be}</span>
                  </p>
                  <p className="mt-1 text-[13px] text-muted">{e.explanation}</p>
                </li>
              ))}
            </ul>
          )}

          {(s.applied?.learned.length ?? 0) > 0 && (
            <p className="mt-4 flex flex-wrap items-center gap-2 text-[13px] text-muted">
              <Check size={13} /> Now known:
              {s.applied!.learned.map((l) => (
                <span key={l} className="serif text-[15px] italic text-fg">
                  {l}
                </span>
              ))}
            </p>
          )}
          {ex.skills && ex.skills.length > 0 && (
            <div className="mt-4 flex flex-wrap gap-1.5">
              {ex.skills.map((k) => (
                <span key={k} className="chip">
                  {k}
                </span>
              ))}
            </div>
          )}
        </div>
      </Card>

      {s.qa.length > 0 && (
        <div className="space-y-3">
          {s.qa.map((qa, i) => (
            <div key={i} className="card card-body space-y-2.5">
              <p className="flex gap-2.5">
                <span className="label mt-0.5 w-8 flex-none">You</span>
                <span className="font-semibold">{qa.q}</span>
              </p>
              <div className="flex gap-2.5">
                <span className="label mt-0.5 w-8 flex-none">Tutor</span>
                {qa.a ? <p className="prose">{qa.a}</p> : <Working>The tutor is answering</Working>}
              </div>
            </div>
          ))}
        </div>
      )}

      {showWords && <WordTable words={ex.words} />}

      {asking && s.phase === "feedback" ? (
        <div>
          <Field
            placeholder="Ask about this sentence"
            button="Ask"
            disabled={working}
            onSubmit={(question) => {
              setAsking(false);
              void act({ type: "ask", question });
            }}
          />
          <button className="btn btn-sm btn-quiet -mt-9" onClick={() => setAsking(false)}>
            Never mind
          </button>
        </div>
      ) : (
        <div className="flex flex-wrap items-center gap-2">
          {s.phase === "ask_waiting" ? (
            <button className="btn btn-sm" onClick={() => act({ type: "cancel_wait" })}>
              Cancel the question
            </button>
          ) : (
            <>
              <button className="btn btn-sm" onClick={() => act({ type: "retry" })} disabled={working}>
                Try again
              </button>
              {!s.gave_up && (
                <button className="btn btn-sm" onClick={() => setEveryWord(!everyWord)} aria-pressed={everyWord}>
                  {everyWord ? "Hide the words" : "Every word"}
                </button>
              )}
              {view?.ai && (
                <button className="btn btn-sm" onClick={() => setAsking(true)} disabled={working}>
                  Ask a question
                </button>
              )}
              <button className="btn btn-primary ml-auto" onClick={() => act({ type: "next" })} disabled={working}>
                {s.has_fixes ? "Correct it" : "Continue"} <Key />
              </button>
            </>
          )}
        </div>
      )}
    </>
  );
}

function Summary({ s }: { s: SessionView }) {
  const { act, busy } = useTutor();
  const sum = s.summary!;
  const working = busy !== null;
  const warmup = s.mode === "warmup";
  useEnter(working ? null : () => act(sum.next ? { type: "continue" } : { type: "close" }));

  // The placement check has one result: where to start.
  if (sum.placed)
    return (
      <div className="page rise">
        <div className="mb-6 text-center" style={toneVars(modeTone(s.mode))}>
          <span className="tile tile-solid pop mx-auto mb-4 !h-12 !w-12 !rounded-2xl">
            <Check size={24} strokeWidth={2.6} />
          </span>
          <h1 className="title">Your starting point</h1>
          <p className="subtitle mx-auto mt-1 max-w-[52ch]">
            Your sentences will start at about {sum.level_band} ({sum.level_label.toLowerCase()}) difficulty, as hard as the ones you just found comfortable, and keep adjusting from there.
          </p>
        </div>
        <Card left="What this means" right={`${sum.cefr.band} · ${sum.cefr.name}`}>
          <div className="card-body text-[13.5px] text-muted">
            <p>
              {sum.cefr.band === sum.level_band
                ? `Your reading level shows as ${sum.cefr.band}.`
                : `Your reading level shows as ${sum.cefr.band} for now. It rises only when your vocabulary and grammar have been shown in real work, so it starts low for everyone and catches up as you read.`}
            </p>
            <p className="mt-2">If the first sentences feel wrong, the check can be taken again from Settings.</p>
          </div>
        </Card>
        <div className="mt-4 flex flex-wrap justify-center gap-2">
          {sum.next && (
            <button className="btn btn-primary btn-lg" onClick={() => act({ type: "continue" })} disabled={working}>
              Begin: {sum.next.title} <ArrowRight size={16} />
            </button>
          )}
          <Link href="/" className="btn btn-lg btn-quiet" onClick={() => void act({ type: "close" })}>
            Back to today
          </Link>
        </div>
      </div>
    );

  const line = (label: string, value: ReactNode) => (
    <div className="flex items-baseline justify-between gap-4 border-t border-line py-2.5 first:border-t-0">
      <span className="text-muted">{label}</span>
      <span className="text-right">{value}</span>
    </div>
  );

  return (
    <div className="page rise">
      <div className="mb-6 text-center" style={toneVars(modeTone(s.mode))}>
        <span className="tile tile-solid pop mx-auto mb-4 !h-12 !w-12 !rounded-2xl">
          <Check size={24} strokeWidth={2.6} />
        </span>
        <h1 className="title">Session complete</h1>
        <p className="subtitle mt-1">
          {warmup ? `${sum.probes_right} of ${sum.probes_asked} forms right.` : `${plural(sum.scores.length, "sentence")}, ${percent(sum.average)} on average.`}
        </p>
      </div>

      <Card left={s.label} right={`${sum.cefr.band} · ${sum.cefr.name}`}>
        <div className="card-body">
          {sum.scores.length > 0 && (
            <div className="mb-4 flex h-16 items-end gap-1.5" aria-label="Scores, in order">
              {sum.scores.map((x, i) => (
                <span key={i} className="max-w-7 flex-1 rounded-md bg-primary" style={{ height: `${Math.max(8, x * 100)}%`, opacity: 0.35 + 0.65 * x }} title={percent(x)} />
              ))}
            </div>
          )}
          {sum.probes_asked > 0 && !warmup && line("Quick checks", `${sum.probes_right} of ${sum.probes_asked} right`)}
          {sum.learned.length > 0 &&
            line(
              "Words now known",
              <span className="serif text-[16px] italic" lang="la">
                {sum.learned.join(" · ")}
              </span>,
            )}
          {sum.stored.length > 0 &&
            line(
              "Stored for review",
              <span className="serif text-[16px] italic" lang="la" title={sum.stored.map((w) => `${w.lemma}: ${w.gloss}`).join("\n")}>
                {sum.stored.map((w) => w.lemma).join(" · ")}
              </span>,
            )}
        </div>
      </Card>

      <div className="mt-4 space-y-2.5">
        {sum.next ? (
          <button className="card flex w-full items-center gap-4 px-5 py-4 text-left transition-colors hover:border-line-strong" onClick={() => act({ type: "continue" })} disabled={working}>
            <span className="min-w-0 flex-1">
              <span className="label">Next in today&rsquo;s plan</span>
              <span className="mt-0.5 block text-[15.5px] font-medium">{sum.next.title}</span>
              <span className="text-[13px] text-muted">{sum.next.reason}</span>
            </span>
            <span className="btn btn-primary btn-icon flex-none">
              <ArrowRight size={16} />
            </span>
          </button>
        ) : (
          <p className="py-2 text-center text-muted">Today&rsquo;s plan is done.</p>
        )}
        {sum.offer && (
          <button className="card flex w-full items-center gap-4 px-5 py-4 text-left transition-colors hover:border-line-strong" onClick={() => act({ type: "recommended" })} disabled={working}>
            <span className="min-w-0 flex-1">
              <span className="label">Worth drilling</span>
              <span className="mt-0.5 block text-[15.5px] font-medium">{sum.offer.title}</span>
              <span className="text-[13px] text-muted">{sum.offer.reason}</span>
            </span>
            <span className="btn btn-icon flex-none">
              <ArrowRight size={16} />
            </span>
          </button>
        )}
        <div className="flex justify-center pt-3">
          <Link href="/" className="btn btn-quiet" onClick={() => void act({ type: "close" })}>
            Back to today
          </Link>
        </div>
      </div>
    </div>
  );
}
