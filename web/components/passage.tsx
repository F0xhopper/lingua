"use client";

import { useState } from "react";
import { ArrowRight, Check, Minus, X } from "lucide-react";
import { Guide } from "@/components/guide";
import { headword, Latin } from "@/components/latin";
import { Pilcrow } from "@/components/ornaments";
import { Card, Working } from "@/components/ui";
import { plural } from "@/lib/format";
import { useReading } from "@/lib/hooks";
import { TONE, toneVars } from "@/lib/tones";
import { useTutor } from "@/lib/tutor";
import type { PassageView } from "@/lib/types";

const RESULT = { correct: "Followed", partial: "Partly", wrong: "Missed" } as const;

export function Passage({ p }: { p: PassageView }) {
  const { act, busy } = useTutor();
  const working = busy !== null;
  const [answers, setAnswers] = useState<string[]>([]);
  const [marked, setMarked] = useState<Set<number>>(new Set());
  const [english, setEnglish] = useState(false);
  const macrons = useReading().reading.macrons === "on";

  const reading = p.phase === "reading" || p.phase === "questions";
  const again = p.phase === "again";
  // After the questions, a sentence nobody asked about can still be marked as not followed.
  const unasked = p.phase === "results" ? p.sentences.filter((s) => !s.asked) : [];
  const markable = (i: number) => p.phase === "mark" || (p.phase === "results" && !p.sentences[i].asked);
  const missed = p.results.filter((r) => r.result !== "correct").length;
  const toggle = (i: number) =>
    setMarked((m) => {
      const n = new Set(m);
      if (!n.delete(i)) n.add(i);
      return n;
    });

  return (
    <div className="page rise" style={toneVars(TONE.read)}>
      <div className="mb-6 flex items-start justify-between gap-4">
        <div>
          <div className="label mb-1 flex items-center gap-1.5">
            <Pilcrow size={11} style={{ color: "var(--tone-line)" }} /> {again ? "Once more, to finish" : p.reread ? "Reading again" : p.free ? "Reading on" : "Reading"}
          </div>
          <h1 className="title !text-[24px]">{p.title}</h1>
        </div>
        {!again && (
          <button className="btn btn-sm btn-quiet" onClick={() => act({ type: "close" })} disabled={working}>
            Leave
          </button>
        )}
      </div>

      {p.phase === "reading" && (
        <Guide id="reading" title="How reading works">
          <ul>
            <li>Read the passage through for its meaning. Do not translate it word by word.</li>
            <li>Words that are probably new to you are listed above the passage with their meanings.</li>
            <li>Tap any other word for its <b>Meaning</b> or its <b>Parse</b>. Both are free here. Asking for a meaning stores the word for review; asking for a parse does not.</li>
            <li>{p.reread ? "This passage is one you have read before: there are no questions this time." : p.free ? "You are reading on: there are no questions, and the next passage follows this one for as long as you like." : "Afterwards you answer a few questions in English, or mark what you did not follow, and translate only those sentences. Then you read the passage once more, with its English to hand."}</li>
          </ul>
        </Guide>
      )}

      {reading && p.new_words.length > 0 && (
        <div className="inset mb-4 px-4 py-3" aria-label="New words in this passage">
          <div className="label mb-2">New words in this passage</div>
          <ul className="grid gap-x-6 gap-y-1 text-[13.5px] sm:grid-cols-2">
            {p.new_words.map((w) => (
              <li key={w.lemma}>
                <span className="serif text-[16px] italic" lang="la">{headword(w, macrons)}</span>
                <span className="text-muted"> — {w.gloss}</span>
              </li>
            ))}
          </ul>
        </div>
      )}

      {/* Keyed by the passage, so that an open word does not carry over to the next one. */}
      <div className="leaf space-y-4" key={p.title}>
        {p.sentences.map((s, i) => (
          <div key={s.n} className="cited grid grid-cols-[2rem_minmax(0,1fr)] gap-x-2" data-cite={s.citation}>
            {markable(i) ? (
              <button
                className="btn btn-icon !h-7 !w-7 mt-1"
                onClick={() => toggle(i)}
                aria-pressed={marked.has(i)}
                aria-label={`Sentence ${s.n}: ${marked.has(i) ? "marked as not followed" : "followed"}`}
                style={marked.has(i) ? { background: "var(--primary)", color: "var(--ink)" } : undefined}
              >
                {marked.has(i) ? <X size={13} /> : <span className="num text-[12px] font-semibold">{s.n}</span>}
              </button>
            ) : (
              <span className="num pt-2 text-right text-[12px] font-semibold text-faint" title={s.citation}>
                {s.n}
              </span>
            )}
            <div className="min-w-0">
              <Latin
                small
                versal={i === 0}
                words={s.words}
                busy={working}
                given={reading}
                onGloss={reading ? (wi) => act({ type: "p_gloss", pos: s.words[wi].pos! }) : undefined}
                onParse={reading ? (wi) => act({ type: "p_parse", pos: s.words[wi].pos! }) : undefined}
              />
              {s.reference && (!again || english) && <p className="mt-1 text-[13px] text-muted">{s.reference}</p>}
            </div>
          </div>
        ))}
      </div>

      <div className="mt-6 space-y-5">
        {p.phase === "reading" && (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="max-w-[52ch] text-[13.5px] text-muted">
              {p.free ? "Reading on: no questions. Carry on for as long as you like, and leave when you have had enough." : "Read for meaning; do not translate. Tap a word for its meaning, which stores it for review, or for its parse, which does not."}
              {p.lookups > 0 && ` ${plural(p.lookups, "word")} stored so far.`}
            </p>
            {p.waiting ? (
              <span className="flex items-center gap-3">
                <Working>Writing the questions</Working>
                <button className="btn btn-sm" onClick={() => act({ type: "cancel_wait" })}>
                  Cancel
                </button>
              </span>
            ) : (
              <button className="btn btn-primary btn-lg" onClick={() => act({ type: "p_proceed" })} disabled={working}>
                {p.free ? "Next passage" : "I have read it"} <ArrowRight size={15} />
              </button>
            )}
          </div>
        )}

        {p.phase === "questions" && (
          <Card left="Questions" right="Answer in English">
            <form
              className="card-body space-y-5"
              onSubmit={(e) => {
                e.preventDefault();
                void act({ type: "p_answers", answers: p.questions.map((_, i) => answers[i] ?? "") });
              }}
            >
              {p.questions.map((q, i) => (
                <label key={i} className="block">
                  <span className="mb-1.5 flex gap-2.5">
                    <span className="label pt-1">{q.sentence}</span>
                    <span>{q.question}</span>
                  </span>
                  <input
                    className="field"
                    value={answers[i] ?? ""}
                    maxLength={600}
                    autoFocus={i === 0}
                    onChange={(e) => setAnswers((a) => Object.assign([...a], { [i]: e.target.value }))}
                    placeholder="Your answer"
                  />
                </label>
              ))}
              <div className="flex items-center justify-between gap-3">
                <span className="text-[12.5px] text-faint">The Latin stays above: look back at it as much as you like.</span>
                <button className="btn btn-primary" disabled={working}>
                  Check my answers
                </button>
              </div>
            </form>
          </Card>
        )}

        {p.phase === "checking" && (
          <div className="card card-body flex items-center justify-between gap-3">
            <Working>The tutor is checking your answers</Working>
            <button className="btn btn-sm" onClick={() => act({ type: "cancel_wait" })}>
              Cancel
            </button>
          </div>
        )}

        {p.phase === "results" && (
          <>
            <div className="space-y-2.5">
              {p.results.map((r, i) => (
                <div key={i} className="card card-body">
                  <div className="flex items-center justify-between gap-3">
                    <span className="label">Sentence {r.sentence}</span>
                    <span className={`chip ${r.result === "correct" ? "chip-solid" : ""}`}>
                      {r.result === "correct" ? <Check size={12} /> : r.result === "partial" ? <Minus size={12} /> : <X size={12} />}
                      {RESULT[r.result]}
                    </span>
                  </div>
                  <p className="mt-2 font-medium">{r.question}</p>
                  <p className="mt-1 text-[13.5px]">
                    <span className="label mr-2">You</span>
                    {r.yours || "(no answer)"}
                  </p>
                  {r.model !== null ? (
                    <>
                      <p className="mt-0.5 text-[13.5px]">
                        <span className="label mr-2">Answer</span>
                        {r.model}
                      </p>
                      <p className="mt-2 text-[13px] text-muted">{r.comment}</p>
                    </>
                  ) : (
                    <p className="mt-2 text-[13px] text-muted">The answer is kept back: you translate this sentence next, and see it then.</p>
                  )}
                </div>
              ))}
            </div>
            {unasked.length > 0 && (
              <p className="text-[13.5px] text-muted">
                No question was asked about {unasked.length === 1 ? "sentence" : "sentences"} {unasked.map((s) => s.n).join(", ")}. If you did not follow {unasked.length === 1 ? "it" : "one"}, tap its number above and it will be translated too.
                {marked.size > 0 && ` ${plural(marked.size, "sentence")} marked.`}
              </p>
            )}
            <div className="flex flex-wrap items-center justify-between gap-3">
              <span className="max-w-[52ch] text-[13.5px] text-muted">
                {missed + marked.size === 0
                  ? "You followed all of it. One more read through, and it is done."
                  : `${plural(missed + marked.size, "sentence")} to translate in full, then the whole passage once more with its English.`}
              </span>
              <button className="btn btn-primary" onClick={() => act({ type: "p_finish", unsure: [...marked] })} disabled={working}>
                Continue <ArrowRight size={15} />
              </button>
            </div>
          </>
        )}

        {again && (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="max-w-[52ch]">
              <p className="text-[13.5px] text-muted">Read it through once more, now that you have worked through it. This is the reading that sticks. Every word opens freely, and nothing more is stored.</p>
              <label className="mt-3 flex cursor-pointer items-center gap-2 text-[13.5px]">
                <input type="checkbox" checked={english} onChange={(e) => setEnglish(e.target.checked)} className="accent-[var(--primary)]" />
                Show the English under each sentence
              </label>
            </div>
            <button className="btn btn-primary btn-lg" onClick={() => act({ type: "p_done" })} disabled={working}>
              Done <ArrowRight size={15} />
            </button>
          </div>
        )}

        {p.phase === "mark" && (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="max-w-[52ch] text-[13.5px] text-muted">
              Tap the number of any sentence you did not follow. Those come next, to translate in full.
              {marked.size > 0 && ` ${plural(marked.size, "sentence")} marked.`}
            </p>
            <button className="btn btn-primary btn-lg" onClick={() => act({ type: "p_mark", sentences: [...marked] })} disabled={working}>
              {marked.size === 0 ? "I followed it all" : "Translate those"} <ArrowRight size={15} />
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
