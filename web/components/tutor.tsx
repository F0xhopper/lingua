"use client";

import { useRouter } from "next/navigation";
import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import Link from "next/link";
import { ArrowUp, Check, Copy, CornerDownLeft, Eye, Maximize2, Square, ThumbsDown, ThumbsUp, Trash2, X } from "lucide-react";
import { TutorMark } from "@/components/ornaments";
import { Working } from "@/components/ui";
import { api, ApiError, stream } from "@/lib/api";
import { findCited, flash } from "@/lib/flash";
import { toneVars } from "@/lib/tones";
import { useTutor } from "@/lib/tutor";
import type { TutorChat, TutorSource, TutorTurn } from "@/lib/types";

/** Text with its citations made tappable. A marker with no passage behind it stays plain text. */
function Cited({ text, sources, open, onOpen }: { text: string; sources: TutorSource[]; open: number | null; onOpen: (n: number | null) => void }) {
  const has = (n: number) => sources.some((s) => s.n === n);
  return (
    <>
      {text.split(/\n{2,}/).map((para, i) => (
        <p key={i} className="prose mt-2 first:mt-0">
          {para.split(/(\[\d+(?:\s*,\s*\d+)*\])/).map((part, j) => {
            const nums = /^\[[\d,\s]+\]$/.test(part) ? part.slice(1, -1).split(",").map((x) => Number(x.trim())) : null;
            if (!nums || !nums.some(has)) return <Fragment key={j}>{part}</Fragment>;
            return (
              <Fragment key={j}>
                {nums.map((n) =>
                  has(n) ? (
                    <button key={n} className="cite" aria-expanded={open === n} aria-label={`Open passage ${n}`} onClick={() => onOpen(open === n ? null : n)}>
                      {n}
                    </button>
                  ) : (
                    <Fragment key={n}>[{n}]</Fragment>
                  ),
                )}
              </Fragment>
            );
          })}
        </p>
      ))}
    </>
  );
}

/** One question and its answer, set as a gloss: the answer down a ruled margin, its passages beneath. */
function Entry({ turn, onOffer, onFeedback, onShow }: { turn: TutorTurn; onOffer: (i: number) => void; onFeedback: (helpful: boolean | null) => void; onShow: (citation: string, auto: boolean) => void }) {
  const [open, setOpenRaw] = useState<number | null>(null);
  const [onPage, setOnPage] = useState(false);
  const [copied, setCopied] = useState(false);
  const shown = turn.sources.find((s) => s.n === open);
  // Opening a passage that is on the page also takes the reader to it there.
  const setOpen = (n: number | null) => {
    setOpenRaw(n);
    const source = turn.sources.find((s) => s.n === n);
    const there = source ? findCited(source.citation) !== null : false;
    setOnPage(there);
    if (source && there) onShow(source.citation, true);
  };
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(turn.a);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {}
  };
  return (
    <article>
      <h3 className="text-[14px] font-semibold leading-snug">{turn.q}</h3>
      <div className="gloss mt-2.5">
        <Cited text={turn.a} sources={turn.sources} open={open} onOpen={setOpen} />
      </div>

      {turn.sources.length > 0 && (
        <div className="mt-3 flex flex-wrap gap-1.5" aria-label="Passages cited">
          {turn.sources.map((s) => (
            <button key={s.n} className="chip transition-colors hover:text-fg" aria-expanded={open === s.n} onClick={() => setOpen(open === s.n ? null : s.n)} style={open === s.n ? { background: "var(--vellum)", color: "var(--ink)" } : undefined}>
              <span className="num font-semibold">{s.n}</span> {s.citation}
            </button>
          ))}
        </div>
      )}
      {shown && (
        <div className="leaf leaf-sm rise mt-2">
          <p className="latin-sm" lang="la">
            {shown.latin}
          </p>
          {shown.translation ? <p className="mt-1 text-[13px] text-muted">{shown.translation}</p> : <p className="mt-1 text-[12.5px] text-faint">The translation appears once you have answered.</p>}
          {onPage && (
            <button className="btn btn-sm mt-2.5" onClick={() => onShow(shown.citation, false)}>
              <CornerDownLeft size={13} /> Show in the text
            </button>
          )}
        </div>
      )}

      <div className="mt-3 flex flex-wrap items-center gap-1.5">
        {turn.offers.map((o, i) => (
          <button key={o.label} className="btn btn-sm" onClick={() => onOffer(i)}>
            {o.label}
          </button>
        ))}
        <span className="ml-auto flex items-center">
          <button className="btn btn-icon btn-quiet !h-8 !w-8" onClick={copy} aria-label="Copy the answer" title="Copy">
            {copied ? <Check size={14} /> : <Copy size={14} />}
          </button>
          {turn.id > 0 && (
            <>
              <button className="btn btn-icon btn-quiet !h-8 !w-8" onClick={() => onFeedback(turn.helpful === true ? null : true)} aria-label="This helped" aria-pressed={turn.helpful === true} title="This helped" style={turn.helpful === true ? { color: "var(--accent)" } : undefined}>
                <ThumbsUp size={14} />
              </button>
              <button className="btn btn-icon btn-quiet !h-8 !w-8" onClick={() => onFeedback(turn.helpful === false ? null : false)} aria-label="This did not help" aria-pressed={turn.helpful === false} title="This did not help" style={turn.helpful === false ? { color: "var(--warn)" } : undefined}>
                <ThumbsDown size={14} />
              </button>
            </>
          )}
        </span>
      </div>
    </article>
  );
}

const NO_DRAFT = { text: "", n: 0 };

/**
 * The Latin tutor. Beside a text it is a column on a wide screen, so the sentence being
 * asked about stays in view, and a sheet on a narrow one. With `page` it is a page of its
 * own, for sitting down to talk: the same conversation, with room, and fuller answers.
 * Answers arrive as they are written.
 */
export function Tutor({ onClose, draft = NO_DRAFT, page = false }: { onClose?: () => void; draft?: { text: string; n: number }; page?: boolean }) {
  const router = useRouter();
  const { view, act } = useTutor();
  const [chat, setChat] = useState<TutorChat | null>(null);
  const [asking, setAsking] = useState<string | null>(null);
  const [partial, setPartial] = useState("");
  // What the tutor found for the question, shown while it reads and writes.
  const [found, setFound] = useState<{ n: number; citation: string }[] | null>(null);
  const [slow, setSlow] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [text, setText] = useState(draft.text);
  const [seen, setSeen] = useState(draft.n);
  const end = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  const abort = useRef<AbortController | null>(null);

  // A question handed over from elsewhere (a word, the command palette) lands in the box.
  if (draft.n !== seen) {
    setSeen(draft.n);
    setText(draft.text);
  }

  // What is on screen decides the suggestions and the hints-only rule, so look again when it changes.
  const where = `${view?.session?.exercise?.id ?? ""}:${view?.session?.phase ?? ""}:${view?.passage?.title ?? ""}:${view?.passage?.phase ?? ""}`;
  const load = useCallback(async () => {
    try {
      setChat(await api<TutorChat>("/tutor"));
    } catch (e) {
      setError(e instanceof ApiError ? e.message : "Something went wrong.");
    }
  }, []);
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- fetch on open; state is set after the await
    void load();
  }, [where, load]);

  useEffect(() => {
    box.current?.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !document.querySelector('[aria-modal="true"]')) onClose?.();
    };
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("keydown", key);
      abort.current?.abort();
    };
  }, [onClose]);

  useEffect(() => {
    end.current?.scrollIntoView({ block: "end" });
  }, [chat?.turns.length, asking, partial]);

  const ask = async (question: string) => {
    const q = question.trim();
    if (!q || asking) return;
    setAsking(q);
    setPartial("");
    setFound(null);
    setSlow(false);
    setError(null);
    // A long silence is said out loud, so it does not look stuck.
    const patience = window.setTimeout(() => setSlow(true), 9000);
    setText("");
    const control = new AbortController();
    abort.current = control;
    let ended = false;
    try {
      await stream(
        "/tutor/stream",
        { question: q, page },
        (event, data) => {
          if (event === "status") setFound((data as { passages: { n: number; citation: string }[] }).passages ?? []);
          else if (event === "delta") setPartial((p) => p + (data as { text: string }).text);
          else if (event === "done") {
            ended = true;
            setChat(data as TutorChat);
          } else if (event === "error") {
            ended = true;
            setError((data as { message: string }).message);
            setText(q);
          }
        },
        control.signal,
      );
      // The connection closed before the answer finished.
      if (!ended) {
        setError("The answer was cut off before it finished. Your question is back in the box to send again.");
        setText(q);
      }
    } catch (e) {
      if ((e as Error).name !== "AbortError") {
        setError(e instanceof ApiError ? e.message : "Something went wrong.");
        setText(q);
      }
    } finally {
      window.clearTimeout(patience);
      setAsking(null);
      setPartial("");
      setFound(null);
      setSlow(false);
      abort.current = null;
    }
  };

  const stop = () => abort.current?.abort();
  const clear = async () => {
    try {
      setChat(await api<TutorChat>("/tutor/clear", {}));
      setError(null);
    } catch {}
  };
  const feedback = async (id: number, helpful: boolean | null) => {
    // Show it at once; the server's copy follows.
    setChat((c) => (c ? { ...c, turns: c.turns.map((t) => (t.id === id ? { ...t, helpful } : t)) } : c));
    try {
      setChat(await api<TutorChat>("/tutor/feedback", { id, helpful }));
    } catch {}
  };
  const take = async (turn: TutorTurn, i: number) => {
    const v = await act(turn.offers[i].action);
    if (v?.session || v?.passage) {
      router.push("/session");
      // Where the tutor is a sheet over the page, get out of the way of what was just started.
      if (window.matchMedia("(max-width: 1179px)").matches) onClose?.();
    }
  };

  // Take the reader to a cited sentence. Where the tutor covers the page (a sheet), opening a
  // passage does not move anything: the reader asks for it, and the sheet gets out of the way.
  const show = (citation: string, auto: boolean) => {
    const sheet = window.matchMedia("(max-width: 1179px)").matches;
    if (auto && sheet) return;
    if (sheet) onClose?.();
    window.setTimeout(() => {
      const el = findCited(citation);
      if (el) flash(el);
    }, sheet ? 120 : 0);
  };

  // While waiting: what stage the answer is at, in plain words.
  const status =
    found === null
      ? "Looking through the text"
      : slow
        ? "Still working on it"
        : found.length === 0
          ? "Nothing in the text for this; answering from grammar"
          : `Reading ${found.length === 1 ? "the passage" : `${found.length} passages`} and writing`;

  const turns = chat?.turns ?? [];
  const ctx = chat?.context;

  // What the tutor can see, said out loud.
  const sees = (
    <div className={`flex flex-wrap items-center gap-1.5 ${page ? "" : "px-5 pb-3"}`} aria-label="What the tutor can see">
      <span className="chip">
        <Eye size={12} /> {ctx?.label ? ctx.label : "Your record, no sentence open"}
      </span>
      {ctx?.hints_only && (
        <span className="chip chip-solid" style={toneVars("var(--clay)")} title="While you are still working on it, the tutor gives hints and not the answer">
          Hints only
        </span>
      )}
    </div>
  );

  const conversation = (
    <>
      {turns.length === 0 && !asking && (
        <div className="pt-1">
          <p className={page ? "text-[17px] font-semibold" : "text-[15px] font-semibold"}>{page ? "What would you like to work on?" : "Ask me anything about Latin."}</p>
          <p className="mt-1 max-w-[60ch] text-[13.5px] text-muted">
            {page
              ? "Ask about a word, a form, a rule, or how to read. Name a verse, such as John 3:16, and I will fetch it and go through it with you. I can see your record, and I remember what we have said here."
              : "I can see the sentence you are on and what you have found hard. While you are still translating I only give hints."}
          </p>
          <div className={`mt-4 grid gap-1.5 ${page ? "sm:grid-cols-2" : ""}`}>
            {(chat?.suggestions ?? []).map((s) => (
              <button key={s} className="inset flex w-full items-center justify-between gap-3 px-3.5 py-2.5 text-left text-[13.5px] font-medium transition-colors hover:bg-mark" onClick={() => ask(s)}>
                {s} <ArrowUp size={14} className="flex-none rotate-45 text-faint" />
              </button>
            ))}
          </div>
        </div>
      )}
      {turns.map((t) => (
        <Entry key={t.id || t.q} turn={t} onOffer={(i) => take(t, i)} onFeedback={(h) => feedback(t.id, h)} onShow={show} />
      ))}
      {asking && (
        <article>
          <h3 className="text-[14px] font-semibold leading-snug">{asking}</h3>
          <div className="gloss mt-2.5">
            {partial ? (
              <p className="prose whitespace-pre-wrap">
                {partial}
                <span className="caret" aria-hidden />
              </p>
            ) : (
              <Working>{status}</Working>
            )}
          </div>
          {/* The passages the answer is being built from, before a word of it is written. */}
          {found && found.length > 0 && (
            <div className="rise mt-3 flex flex-wrap gap-1.5" aria-label="Passages found">
              {found.map((f) => (
                <span key={f.n} className="chip">
                  <span className="num font-semibold">{f.n}</span> {f.citation}
                </span>
              ))}
            </div>
          )}
        </article>
      )}
      {error && (
        <p className="inset px-3.5 py-2.5 text-[13px]" role="alert">
          {error}
        </p>
      )}
      <div ref={end} />
    </>
  );

  const composer = (
    <>
      {turns.length > 0 && !asking && (chat?.suggestions.length ?? 0) > 0 && (
        <div className="mb-2.5 flex flex-wrap gap-1.5">
          {chat!.suggestions.slice(0, page ? 4 : 3).map((s) => (
            <button key={s} className="chip !h-auto py-1.5 text-left transition-colors hover:text-fg" onClick={() => ask(s)}>
              {s}
            </button>
          ))}
        </div>
      )}
      <form
        className="flex items-end gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          void ask(text);
        }}
      >
        <textarea
          ref={box}
          className="field !py-3"
          rows={page ? Math.min(6, Math.max(1, text.split("\n").length, Math.ceil(text.length / 80))) : text.length > 44 ? 2 : 1}
          placeholder={page ? "Ask about a word, a form, a rule, or a verse such as John 3:16" : "Ask about a word, a form or a rule"}
          value={text}
          maxLength={600}
          aria-label="Your question for the tutor"
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void ask(text);
            }
          }}
        />
        {asking ? (
          <button type="button" className="btn btn-icon !h-[46px] !w-[46px] flex-none" onClick={stop} aria-label="Stop the answer">
            <Square size={15} fill="currentColor" />
          </button>
        ) : (
          <button className="btn btn-primary btn-icon !h-[46px] !w-[46px] flex-none" disabled={!text.trim()} aria-label="Send">
            <ArrowUp size={19} strokeWidth={2.4} />
          </button>
        )}
      </form>
      <p className="mt-2 min-h-[1em] text-[12px] text-faint">
        {chat && !chat.ai ? "The tutor needs the model, which is not configured on this server." : chat && chat.remaining <= 20 ? `${chat.remaining} question${chat.remaining === 1 ? "" : "s"} left today` : ""}
      </p>
    </>
  );

  if (page)
    return (
      <div className="tutor-page rise">
        <header className="mb-4 flex flex-wrap items-end justify-between gap-3">
          <div>
            <h1 className="title">Tutor</h1>
            <p className="subtitle mt-1.5">A Latin specialist who answers from the text, with the passage behind each point.</p>
          </div>
          {turns.length > 0 && (
            <button className="btn btn-sm btn-quiet" onClick={clear} disabled={asking !== null}>
              <Trash2 size={14} /> Start a new conversation
            </button>
          )}
        </header>
        {sees}
        <div className="tutor-talk space-y-7" aria-live="polite">
          {conversation}
        </div>
        <div className="tutor-ask">{composer}</div>
      </div>
    );

  return (
    <aside className="tutor-panel" role="complementary" aria-label="Latin tutor">
      <header className="flex items-center gap-3 px-5 pb-2 pt-5">
        <TutorMark size={38} />
        <div className="min-w-0 flex-1">
          <h2 className="text-[15px] font-semibold leading-tight">Latin tutor</h2>
          <p className="text-[12.5px] text-muted">Answers from the text, with the passage behind each point</p>
        </div>
        {turns.length > 0 && (
          <button className="btn btn-icon btn-quiet" onClick={clear} disabled={asking !== null} aria-label="Clear the conversation" title="Clear the conversation">
            <Trash2 size={16} />
          </button>
        )}
        {/* The same conversation, with room: the tutor's own page. */}
        <Link href="/tutor" className="btn btn-icon btn-quiet" aria-label="Open the tutor as a page" title="Open as a page" onClick={() => onClose?.()}>
          <Maximize2 size={15} />
        </Link>
        <button className="btn btn-icon btn-quiet" onClick={() => onClose?.()} aria-label="Close the tutor">
          <X size={18} />
        </button>
      </header>
      {sees}
      <div className="scroll space-y-6 px-5 py-2" aria-live="polite">
        {conversation}
      </div>
      <div className="px-4 pb-4 pt-2">{composer}</div>
    </aside>
  );
}
