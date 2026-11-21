"use client";

import { useState } from "react";
import { ArrowRight, Check, Minus, X } from "lucide-react";
import { Guide } from "@/components/guide";
import { Latin } from "@/components/latin";
import { Pilcrow } from "@/components/ornaments";
import { Card, Working } from "@/components/ui";
import { plural } from "@/lib/format";
import { TONE, toneVars } from "@/lib/tones";
import { useTutor } from "@/lib/tutor";
import type { PassageView } from "@/lib/types";

const RESULT = { correct: "Followed", partial: "Partly", wrong: "Missed" } as const;

export function Passage({ p }: { p: PassageView }) {
  const { act, busy } = useTutor();
  const working = busy !== null;
  const [answers, setAnswers] = useState<string[]>([]);
  // Which question is on screen.
  const [step, setStep] = useState(0);
  const [marked, setMarked] = useState<Set<number>>(new Set());

  const reading = p.phase === "reading" || p.phase === "questions";
  const again = p.phase === "again";
  // After the questions, a sentence nobody asked about can still be marked as not followed.
  const unasked = p.phase === "results" ? p.sentences.filter((s) => !s.asked) : [];
  const markable = (i: number) => p.phase === "mark" || (p.phase === "results" && !p.sentences[i].asked);
  // Sentences to translate after the questions: those whose answer is kept back, and any
  // marked by hand, two at most. The rest is met again in the last read-through.
  const missed = new Set(p.results.filter((r) => r.model === null).map((r) => r.sentence)).size;
  const redo = Math.min(2, missed + marked.size);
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
            <li>Tap any word and <b>Look up</b> shows its meaning and its form. It is free here, and the word is added to your review words. Quicker: hold <b>Alt</b> and point at a word, or on a phone rest a finger on it.</li>
            <li>{p.reread ? "This passage is one you have read before: there are no questions this time." : p.free ? "You are reading on: there are no questions, and the next passage follows this one for as long as you like." : "Afterwards there is one question on the passage as a whole, and usually one on a detail. A detail you get wrong is translated in full. Then you read the passage once more, with its English."}</li>
          </ul>
        </Guide>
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
                onGloss={reading ? (wi) => act({ type: "p_gloss", pos: s.words[wi].pos! }) : undefined}
              />
              {s.reference && <p className="mt-1 text-[13px] text-muted">{s.reference}</p>}
            </div>
          </div>
        ))}
      </div>

      <div className="mt-6 space-y-5">
        {p.phase === "reading" && (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="max-w-[52ch] text-[13.5px] text-muted">
              {p.free ? "Reading on: no questions. Carry on for as long as you like, and leave when you have had enough." : "Read for meaning; do not translate. Tap a word to look it up: that stores it for review."}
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

        {p.phase === "questions" && p.questions[step] && (
          // One question at a time: a later question is not there to give an earlier answer away.
          <Card left={p.questions.length === 1 ? "A question" : `Question ${step + 1} of ${p.questions.length}`} right={p.questions[step].sentence === 0 ? "On the whole passage" : `On sentence ${p.questions[step].sentence}`}>
            <form
              className="card-body space-y-4"
              onSubmit={(e) => {
                e.preventDefault();
                if (step + 1 < p.questions.length) return setStep(step + 1);
                void act({ type: "p_answers", answers: p.questions.map((_, i) => answers[i] ?? "") });
              }}
            >
              <p className="font-medium">{p.questions[step].question}</p>
              {p.questions[step].options.length > 0 ? (
                <div className="grid gap-2" role="radiogroup" aria-label={p.questions[step].question}>
                  {p.questions[step].options.map((o) => (
                    <button
                      key={o}
                      type="button"
                      role="radio"
                      aria-checked={answers[step] === o}
                      className="inset px-4 py-2.5 text-left text-[14px] transition-colors hover:bg-raised"
                      style={answers[step] === o ? { background: "var(--primary)", color: "var(--ink)" } : undefined}
                      onClick={() => setAnswers((a) => Object.assign([...a], { [step]: o }))}
                    >
                      {o}
                    </button>
                  ))}
                </div>
              ) : (
                <input
                  key={step}
                  className="field"
                  value={answers[step] ?? ""}
                  maxLength={600}
                  autoFocus
                  onChange={(e) => setAnswers((a) => Object.assign([...a], { [step]: e.target.value }))}
                  placeholder="Your answer, in English"
                  aria-label="Your answer, in English"
                />
              )}
              <div className="flex items-center justify-between gap-3">
                <span className="text-[12.5px] text-faint">The Latin stays above: look back at it as much as you like.</span>
                <button className="btn btn-primary" disabled={working || (p.questions[step].options.length > 0 && !answers[step])}>
                  {step + 1 < p.questions.length ? "Next question" : "Check"}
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
                    <span className="label">{r.sentence === 0 ? "The whole passage" : `Sentence ${r.sentence}`}</span>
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
                      {r.comment && <p className="mt-2 text-[13px] text-muted">{r.comment}</p>}
                    </>
                  ) : (
                    <p className="mt-2 text-[13px] text-muted">The answer is kept back: you translate this sentence next, and see it then.</p>
                  )}
                </div>
              ))}
            </div>
            {unasked.length > 0 && (
              <p className="text-[13.5px] text-muted">
                No question was asked about {unasked.length === 1 ? "sentence" : "sentences"} {unasked.map((s) => s.n).join(", ")}. If you did not follow {unasked.length === 1 ? "it" : "one"}, tap its number above. Two sentences at most are translated.
                {marked.size > 0 && ` ${plural(marked.size, "sentence")} marked.`}
              </p>
            )}
            <div className="flex flex-wrap items-center justify-between gap-3">
              <span className="max-w-[52ch] text-[13.5px] text-muted">
                {redo === 0
                  ? "One more read through, with the English under each sentence, and it is done."
                  : `${plural(redo, "sentence")} to translate, then the whole passage once more with its English.`}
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
              <p className="text-[13.5px] text-muted">Read it through once more, now that you have worked through it, with the English under each sentence. This is the reading that sticks. Every word opens freely, and nothing more is stored.</p>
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
