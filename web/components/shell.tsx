"use client";

import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useCallback, useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { BarChart3, BookOpen, Bookmark, ChevronLeft, ChevronRight, Home, Library, LogOut, MessagesSquare, Moon, MoreHorizontal, PenLine, Search, Settings, Sun, X } from "lucide-react";
import { TutorMark } from "@/components/ornaments";
import { Palette } from "@/components/palette";
import { Shortcuts } from "@/components/shortcuts";
import { Tutor } from "@/components/tutor";
import { api } from "@/lib/api";
import { AUTH_ENABLED } from "@/lib/config";
import { citedOnPage, flash } from "@/lib/flash";
import { reloadTo, useTheme } from "@/lib/hooks";
import { applyReading, parseReading, storedReading } from "@/lib/reading";
import { supabase } from "@/lib/supabase/client";
import { TONE, toneVars } from "@/lib/tones";
import { prefetch, TutorProvider, useTutor } from "@/lib/tutor";
import type { SettingsView } from "@/lib/types";

/**
 * Every entry is a place to go: nothing in the navigation starts a session by itself.
 * `data` is what the page loads, so it can be fetched as soon as its link is pointed at.
 */
type Item = { label: string; href: string; data?: string; icon: typeof BookOpen; tone?: string; foot?: boolean };

const NAV: Item[] = [
  { label: "Today", href: "/", data: "/today", icon: Home },
  { label: "Read", href: "/read", data: "/books", icon: BookOpen, tone: TONE.read },
  { label: "Practise", href: "/practise", data: "/skills", icon: PenLine, tone: TONE.practise },
  { label: "Words", href: "/words", data: "/words", icon: Bookmark, tone: TONE.words },
  { label: "Grammar", href: "/grammar", data: "/grammar", icon: Library, tone: TONE.drill },
  { label: "Tutor", href: "/tutor", data: "/tutor", icon: MessagesSquare },
  { label: "Progress", href: "/progress", data: "/progress", icon: BarChart3, foot: true },
  { label: "Settings", href: "/settings", data: "/settings", icon: Settings, foot: true },
];

/** The four things done every day sit on a phone's tab bar; the rest are under More. */
const TABS = ["Today", "Read", "Practise", "Words"];

/** The second key of "G then …": where each letter goes. */
const GO: Record<string, string> = { t: "/", r: "/read", d: "/practise", w: "/words", g: "/grammar", a: "/tutor", p: "/progress", s: "/settings" };

function Frame({ children }: { children: ReactNode }) {
  const path = usePathname();
  const router = useRouter();
  const { view, notice, noticeLink, dismiss } = useTutor();
  const { theme, toggle } = useTheme();
  const [email, setEmail] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [palette, setPalette] = useState(false);
  const [tutor, setTutor] = useState(false);
  const [help, setHelp] = useState(false);
  const [draft, setDraft] = useState<{ text: string; n: number }>({ text: "", n: 0 });
  const tutorButton = useRef<HTMLButtonElement>(null);

  // Anything in the app can open the tutor, optionally with a question ready to send.
  useEffect(() => {
    const show = (e: Event) => {
      const question = (e as CustomEvent<{ question?: string }>).detail?.question;
      if (question) setDraft((d) => ({ text: question, n: d.n + 1 }));
      setTutor(true);
    };
    window.addEventListener("lingua:tutor", show);
    return () => window.removeEventListener("lingua:tutor", show);
  }, []);
  const closeTutor = useCallback(() => {
    setTutor(false);
    tutorButton.current?.focus();
  }, []);

  // The reading preferences saved with the account win over what this device remembers,
  // so the Latin looks the same on the phone as on the computer.
  useEffect(() => {
    void api<SettingsView>("/settings")
      .then((s) => {
        if (!s.reading) return;
        const saved = parseReading(s.reading);
        if (JSON.stringify(saved) !== JSON.stringify(storedReading())) applyReading(saved);
      })
      .catch(() => {});
  }, []);

  // The shortcuts list can be asked for from the command palette too.
  useEffect(() => {
    const show = () => setHelp(true);
    window.addEventListener("lingua:shortcuts", show);
    return () => window.removeEventListener("lingua:shortcuts", show);
  }, []);

  // Keyboard shortcuts. Cmd/Ctrl+K works anywhere; the single keys only when not typing.
  const leader = useRef(0);
  const sentence = useRef(-1);
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPalette((p) => !p);
        return;
      }
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable)) return;
      // Nothing fires underneath a dialog.
      if (document.querySelector('[aria-modal="true"]')) return;
      const key = e.key.toLowerCase();
      if (Date.now() - leader.current < 1200 && GO[key]) {
        leader.current = 0;
        e.preventDefault();
        router.push(GO[key]);
        return;
      }
      leader.current = 0;
      if (e.key === "?") {
        e.preventDefault();
        setHelp(true);
      } else if (e.key === "/") {
        e.preventDefault();
        setPalette(true);
      } else if (key === "g") {
        leader.current = Date.now();
      } else if (key === "t") {
        e.preventDefault();
        setTutor((open) => !open);
      } else if (e.key === "[" || e.key === "]") {
        // Step through the sentences of whatever text is on the page.
        const all = citedOnPage();
        if (all.length === 0) return;
        e.preventDefault();
        const at = Math.min(sentence.current, all.length - 1);
        const next = e.key === "]" ? Math.min(all.length - 1, at + 1) : Math.max(0, at <= 0 ? 0 : at - 1);
        sentence.current = next;
        flash(all[next]);
      }
    };
    window.addEventListener("keydown", on);
    return () => window.removeEventListener("keydown", on);
  }, [router]);
  // A new page starts from its first sentence.
  useEffect(() => {
    sentence.current = -1;
  }, [path]);

  // Messages show as a toast and clear themselves.
  useEffect(() => {
    if (!notice) return;
    const id = setTimeout(dismiss, 7000);
    return () => clearTimeout(id);
  }, [notice, dismiss]);

  useEffect(() => {
    void supabase()?.auth.getUser().then(({ data }) => setEmail(data.user?.email ?? null));
  }, []);

  const inSession = Boolean((view?.session && view.session.phase !== "summary") || (view?.passage && view.passage.phase !== "done"));
  // What is waiting for review is shown beside Practise, where reviewing is done.
  const due = view?.due ?? 0;
  // The tutor has a page of its own: there, the column beside the page stays shut.
  const onTutorPage = path === "/tutor";
  const beside = tutor && !onTutorPage;
  const signOut = async () => {
    await supabase()?.auth.signOut();
    reloadTo("/login");
  };

  const entry = (item: Item, kind: "nav" | "tab") => {
    const active = path === item.href;
    const Icon = item.icon;
    const badge = item.label === "Practise" && due > 0 ? (due > 99 ? "99+" : String(due)) : null;
    // Items with a pastel carry dark ink on it; the rest invert with the theme.
    const style = (item.tone ? { ...toneVars(item.tone), "--tone-ink": "var(--ink)" } : {}) as CSSProperties;
    const inner =
      kind === "nav" ? (
        <>
          <span className="tile tile-sm">
            <Icon size={16} strokeWidth={1.7} />
          </span>
          <span className="flex-1">{item.label}</span>
          {badge && (
            <span className="badge" title={`${due} due for review`}>
              {badge}
              <span className="sr-only"> due for review</span>
            </span>
          )}
        </>
      ) : (
        <>
          <span className="relative">
            <Icon size={21} strokeWidth={1.9} />
            {badge && (
              <span className="badge badge-dot">
                {badge}
                <span className="sr-only"> due for review</span>
              </span>
            )}
          </span>
          <span>{item.label}</span>
        </>
      );
    const cls = kind === "nav" ? "nav-item" : "tab-item";
    return (
      <Link
        key={item.label}
        href={item.href}
        className={cls}
        style={style}
        data-active={active}
        aria-current={active ? "page" : undefined}
        onClick={() => setMore(false)}
        // Pointing at a page fetches its data, so it is there when the page opens.
        onPointerEnter={() => item.data && !active && prefetch(item.data)}
        onFocus={() => item.data && !active && prefetch(item.data)}
      >
        {inner}
      </Link>
    );
  };

  return (
    <div className="window" data-tutor={beside ? "open" : "closed"}>
      <aside className="rail">
        <nav className="flex flex-col gap-1" aria-label="Study">
          {NAV.filter((n) => !n.foot).map((n) => entry(n, "nav"))}
        </nav>
        <div className="mt-auto flex flex-col gap-1">
          {inSession && path !== "/session" && (
            <Link href="/session" className="mb-2 block rounded-2xl border border-line bg-surface px-3.5 py-3 transition-colors hover:bg-raised">
              <div className="label">In progress</div>
              <div className="mt-0.5 truncate text-[13px] font-medium">{view?.session?.label ?? view?.passage?.title}</div>
            </Link>
          )}
          <nav className="flex flex-col gap-1" aria-label="You">
            {NAV.filter((n) => n.foot).map((n) => entry(n, "nav"))}
          </nav>
          {AUTH_ENABLED && (
            <button className="nav-item" onClick={signOut} title={email ?? undefined}>
              <span className="tile tile-sm">
                <LogOut size={16} strokeWidth={1.7} />
              </span>
              <span className="truncate">Sign out</span>
            </button>
          )}
        </div>
      </aside>

      <div className="main">
        <header className="topbar">
          <div className="ml-auto flex items-center gap-1">
            {/* The mark is a circle set the same distance from the top, bottom and left of the pill. */}
            {/* On the tutor's own page there is nothing to open beside it. */}
            {!onTutorPage && (
              <button ref={tutorButton} className="btn btn-sm mr-1 !pl-1 max-sm:!pr-1" onClick={() => (tutor ? closeTutor() : setTutor(true))} aria-label="Ask the Latin tutor" aria-pressed={tutor}>
                <TutorMark size={26} round />
                <span className="hidden sm:inline">Ask tutor</span>
              </button>
            )}
            <button className="btn btn-icon btn-quiet" onClick={() => setPalette(true)} aria-label="Search and commands" title="Search (⌘K)">
              <Search size={18} strokeWidth={1.9} />
            </button>
            <button className="btn btn-icon btn-quiet" onClick={toggle} aria-label={theme === "dark" ? "Switch to light theme" : "Switch to dark theme"}>
              {theme === "dark" ? <Sun size={18} strokeWidth={1.9} /> : <Moon size={18} strokeWidth={1.9} />}
            </button>
          </div>
        </header>

        <main className="scroll" id="main">
          {children}
        </main>

        {notice && (
          <div className="toast" role="status" aria-live="polite">
            <span className="flex-1">{notice}</span>
            {noticeLink && (
              <Link href={noticeLink.href} className="toast-action" onClick={dismiss}>
                {noticeLink.label}
              </Link>
            )}
            <button onClick={dismiss} aria-label="Dismiss" className="opacity-60 hover:opacity-100">
              <X size={15} />
            </button>
          </div>
        )}
        <Palette open={palette} onClose={() => setPalette(false)} />
        {help && <Shortcuts onClose={() => setHelp(false)} />}

        {/* On a wide screen, the edge between the page and the tutor opens and closes the tutor. */}
        <div className="edge" hidden={onTutorPage}>
          <button onClick={() => (tutor ? closeTutor() : setTutor(true))} aria-label={tutor ? "Hide the tutor column" : "Show the tutor column"} title={tutor ? "Hide the tutor (T)" : "Show the tutor (T)"}>
            {tutor ? <ChevronRight size={14} strokeWidth={2.4} /> : <ChevronLeft size={14} strokeWidth={2.4} />}
          </button>
        </div>

        <nav className="tabbar" aria-label="Main">
          {NAV.filter((n) => TABS.includes(n.label)).map((n) => entry(n, "tab"))}
          <button className="tab-item" onClick={() => setMore((m) => !m)} aria-expanded={more} data-active={more}>
            <MoreHorizontal size={21} strokeWidth={1.9} />
            <span>More</span>
          </button>
        </nav>

        {more && (
          <div className="fixed inset-0 z-20 flex items-end bg-black/60 min-[861px]:hidden" onClick={() => setMore(false)}>
            <div className="w-full rounded-t-2xl bg-surface p-3 pb-6" onClick={(e) => e.stopPropagation()}>
              <div className="flex flex-col gap-1">
                {NAV.filter((n) => !TABS.includes(n.label)).map((n) => entry(n, "nav"))}
                {AUTH_ENABLED && (
                  <button className="nav-item" onClick={signOut}>
                    <span className="tile tile-sm">
                      <LogOut size={15} strokeWidth={2} />
                    </span>
                    <span className="truncate">Sign out{email ? ` (${email})` : ""}</span>
                  </button>
                )}
              </div>
            </div>
          </div>
        )}
      </div>
      {beside && <Tutor onClose={closeTutor} draft={draft} />}
    </div>
  );
}

export function Shell({ children }: { children: ReactNode }) {
  return (
    <TutorProvider>
      <Frame>{children}</Frame>
    </TutorProvider>
  );
}
