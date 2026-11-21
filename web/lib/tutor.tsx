"use client";

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, ApiError } from "@/lib/api";
import type { Action, NoticeLink, TutorView } from "@/lib/types";

interface Tutor {
  /** The session or passage in progress, as the server last reported it. */
  view: TutorView | null;
  /** The action being sent, if any. */
  busy: Action["type"] | null;
  /** A message for the learner: an error, or a note from the tutor. */
  notice: string | null;
  /** Where the message points, when it tells the learner to go somewhere. */
  noticeLink: NoticeLink | null;
  dismiss: () => void;
  act: (action: Action) => Promise<TutorView | null>;
  refresh: (quiet?: boolean) => Promise<TutorView | null>;
  say: (message: string, link?: NoticeLink | null) => void;
  /** Run something that calls the API, showing its error as a message instead of failing silently. */
  safely: (work: () => Promise<void>) => Promise<void>;
  /** True when the first load failed, so there is nothing to show. */
  failed: boolean;
}

/** Actions that start something new, replacing whatever is in progress. */
const STARTERS = new Set<Action["type"]>(["step", "practise", "review", "warmup", "recommended", "drill", "contrast", "word", "read", "read_sentences", "reread", "compose", "placement", "write"]);

/** What would be lost by starting something else, if anything. */
function inProgress(v: TutorView | null): string | null {
  if (v?.passage) return v.passage.title;
  if (v?.session && v.session.phase !== "summary" && v.session.done > 0 && v.session.done < v.session.target) return `${v.session.label} (${v.session.done} of ${v.session.target} done)`;
  return null;
}

const Ctx = createContext<Tutor | null>(null);

export function TutorProvider({ children }: { children: ReactNode }) {
  const [view, setView] = useState<TutorView | null>(null);
  const [busy, setBusy] = useState<Action["type"] | null>(null);
  const [message, setMessage] = useState<{ text: string; link: NoticeLink | null } | null>(null);
  const notice = message?.text ?? null;
  const setNotice = useCallback((text: string | null, link: NoticeLink | null = null) => setMessage(text ? { text, link } : null), []);
  const [failed, setFailed] = useState(false);
  const [leaving, setLeaving] = useState<{ what: string; answer: (go: boolean) => void } | null>(null);
  const inFlight = useRef(0);
  const latest = useRef<TutorView | null>(null);
  useEffect(() => {
    latest.current = view;
  }, [view]);

  const take = useCallback((v: TutorView) => {
    setView(v);
    if (v.notice) setNotice(v.notice, v.notice_link);
    return v;
  }, [setNotice]);

  const refresh = useCallback(
    async (quiet = false) => {
      try {
        const v = take(await api<TutorView>("/state"));
        setFailed(false);
        return v;
      } catch (e) {
        // A background check that fails says nothing: the next one may work.
        if (!quiet) {
          setNotice(e instanceof ApiError ? e.message : "Something went wrong.");
          setFailed(true);
        }
        return null;
      }
    },
    [take, setNotice],
  );

  const safely = useCallback(async (work: () => Promise<void>) => {
    try {
      await work();
    } catch (e) {
      setNotice(e instanceof ApiError ? e.message : "Something went wrong.");
    }
  }, [setNotice]);

  const act = useCallback(
    async (action: Action) => {
      // Starting something else ends what is in progress, so ask first.
      const what = STARTERS.has(action.type) ? inProgress(latest.current) : null;
      if (what) {
        const go = await new Promise<boolean>((answer) => setLeaving({ what, answer }));
        setLeaving(null);
        if (!go) return null;
      }
      inFlight.current += 1;
      setBusy(action.type);
      setNotice(null);
      // Show the waiting state at once for the slow requests.
      if (action.type === "answer") setView((v) => (v?.session ? { ...v, session: { ...v.session, phase: "grading", answer: action.text } } : v));
      if (action.type === "ask") setView((v) => (v?.session ? { ...v, session: { ...v.session, phase: "ask_waiting", qa: [...v.session.qa, { q: action.question, a: "" }] } } : v));
      if (action.type === "p_answers") setView((v) => (v?.passage ? { ...v, passage: { ...v.passage, phase: "checking" } } : v));
      try {
        return take(await api<TutorView>("/action", action));
      } catch (e) {
        setNotice(e instanceof ApiError ? e.message : "Something went wrong.");
        // Whatever happened, show what the server now holds.
        try {
          setView(await api<TutorView>("/state"));
        } catch {}
        return null;
      } finally {
        inFlight.current -= 1;
        if (inFlight.current === 0) setBusy(null);
      }
    },
    [take, setNotice],
  );

  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- fetch on mount; state is set after the await
    void refresh();
  }, [refresh]);

  // While the server is working without a request of ours in flight (questions being written,
  // or a session picked up from another device mid-grading), look again every so often.
  const waiting =
    busy === null &&
    (view?.passage?.waiting === true ||
      view?.passage?.easier?.waiting === true ||
      view?.passage?.phase === "checking" ||
      view?.session?.phase === "grading" ||
      view?.session?.phase === "ask_waiting" ||
      view?.composing === true);
  useEffect(() => {
    if (!waiting) return;
    const id = setInterval(() => void refresh(true), 1800);
    return () => clearInterval(id);
  }, [waiting, refresh]);

  const dismiss = useCallback(() => setNotice(null), [setNotice]);
  const say = useCallback((text: string, link?: NoticeLink | null) => setNotice(text, link ?? null), [setNotice]);
  const value = useMemo<Tutor>(
    () => ({ view, busy, notice, noticeLink: message?.link ?? null, dismiss, act, refresh, say, safely, failed }),
    [view, busy, notice, message, dismiss, act, refresh, say, safely, failed],
  );
  return (
    <Ctx.Provider value={value}>
      {children}
      {leaving && (
        <div className="scrim !items-center !pt-4" role="presentation">
          <div className="palette !max-h-none p-6" role="alertdialog" aria-modal aria-labelledby="leaving-title">
            <h2 id="leaving-title" className="text-[17px] font-bold">
              Leave what you are doing?
            </h2>
            <p className="mt-1.5 text-[14px] text-muted">
              You are in the middle of {leaving.what}. Starting something else ends it. What you have already done is kept.
            </p>
            <div className="mt-5 flex flex-wrap justify-end gap-2">
              <button className="btn" autoFocus onClick={() => leaving.answer(false)}>
                Keep going
              </button>
              <button className="btn btn-primary" onClick={() => leaving.answer(true)}>
                Start the new one
              </button>
            </div>
          </div>
        </div>
      )}
    </Ctx.Provider>
  );
}

export function useTutor(): Tutor {
  const t = useContext(Ctx);
  if (!t) throw new Error("useTutor must be used inside TutorProvider");
  return t;
}

// The last answer for each page's data, and requests already on their way. A page shows
// what it had last time at once and then the fresh copy; nothing here outlives a reload.
const kept = new Map<string, unknown>();
const coming = new Map<string, Promise<unknown>>();

function fetchResource<T>(path: string): Promise<T> {
  const existing = coming.get(path);
  if (existing) return existing as Promise<T>;
  const request = api<T>(path)
    .then((data) => {
      kept.set(path, data);
      return data;
    })
    .finally(() => coming.delete(path));
  coming.set(path, request);
  return request;
}

/** Fetch a page's data before it is opened (on hover or focus of its link), quietly. */
export function prefetch(path: string) {
  void fetchResource(path).catch(() => {});
}

/** Load a page's data from the API, with loading and error states. */
export function useResource<T>(path: string) {
  const [data, setDataRaw] = useState<T | null>(() => (kept.get(path) as T | undefined) ?? null);
  const [error, setError] = useState<string | null>(null);
  const setData = useCallback(
    (value: T) => {
      kept.set(path, value);
      setDataRaw(value);
    },
    [path],
  );
  const load = useCallback(async () => {
    try {
      setDataRaw(await fetchResource<T>(path));
      setError(null);
    } catch (e) {
      // With an earlier copy on screen, a failed refresh is not worth replacing it with an error.
      if (!kept.has(path)) setError(e instanceof ApiError ? e.message : "Something went wrong.");
    }
  }, [path]);
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- fetch on mount; state is set after the await
    void load();
  }, [load]);
  return { data, error, reload: load, setData };
}
