"use client";

import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useCallback, useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { BarChart3, BookOpen, Bookmark, Dumbbell, Feather, Home, LogOut, Moon, MoreHorizontal, PenLine, Repeat2, Search, Settings, Sun, X } from "lucide-react";
import { Logo, TutorMark } from "@/components/ornaments";
import { Palette } from "@/components/palette";
import { Tutor } from "@/components/tutor";
import { AUTH_ENABLED } from "@/lib/config";
import { reloadTo, useTheme } from "@/lib/hooks";
import { supabase } from "@/lib/supabase/client";
import { TONE } from "@/lib/tones";
import { TutorProvider, useTutor } from "@/lib/tutor";
import type { Action } from "@/lib/types";

type Item = { label: string; href?: string; start?: Action; icon: typeof BookOpen; tone?: string; foot?: boolean };

const NAV: Item[] = [
  { label: "Today", href: "/", icon: Home },
  { label: "Read", href: "/read", icon: BookOpen, tone: TONE.read },
  { label: "Practise", start: { type: "practise" }, icon: PenLine, tone: TONE.practise },
  { label: "Drill", href: "/drill", icon: Dumbbell, tone: TONE.drill },
  { label: "Review", start: { type: "review" }, icon: Repeat2, tone: TONE.review },
  { label: "Words", href: "/words", icon: Bookmark, tone: TONE.words },
  { label: "Compose", href: "/compose", icon: Feather, tone: TONE.compose },
  { label: "Progress", href: "/progress", icon: BarChart3, foot: true },
  { label: "Settings", href: "/settings", icon: Settings, foot: true },
];

const TABS = ["Today", "Read", "Drill", "Words"];

function Frame({ children }: { children: ReactNode }) {
  const path = usePathname();
  const router = useRouter();
  const { view, act, busy, notice, dismiss } = useTutor();
  const { theme, toggle } = useTheme();
  const [email, setEmail] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [palette, setPalette] = useState(false);
  const [tutor, setTutor] = useState(false);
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

  // Cmd/Ctrl+K opens the command palette from anywhere.
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPalette((p) => !p);
      }
    };
    window.addEventListener("keydown", on);
    return () => window.removeEventListener("keydown", on);
  }, []);

  // Messages show as a toast and clear themselves.
  useEffect(() => {
    if (!notice) return;
    const id = setTimeout(dismiss, 7000);
    return () => clearTimeout(id);
  }, [notice, dismiss]);

  useEffect(() => {
    void supabase()?.auth.getUser().then(({ data }) => setEmail(data.user?.email ?? null));
  }, []);

  const inSession = Boolean((view?.session && view.session.phase !== "summary") || view?.passage);
  const go = async (item: Item) => {
    setMore(false);
    if (item.start) {
      const v = await act(item.start);
      if (v?.session || v?.passage) router.push("/session");
    }
  };
  const signOut = async () => {
    await supabase()?.auth.signOut();
    reloadTo("/login");
  };

  const entry = (item: Item, kind: "nav" | "tab") => {
    const active = item.href ? path === item.href : false;
    const Icon = item.icon;
    // Items with a pastel carry dark ink on it; the rest invert with the theme.
    const style = (item.tone ? { "--tone": item.tone, "--tone-ink": "var(--ink)" } : {}) as CSSProperties;
    const inner =
      kind === "nav" ? (
        <>
          <span className="tile tile-sm">
            <Icon size={16} strokeWidth={1.7} />
          </span>
          <span>{item.label}</span>
        </>
      ) : (
        <>
          <Icon size={21} strokeWidth={1.9} />
          <span>{item.label}</span>
        </>
      );
    const cls = kind === "nav" ? "nav-item" : "tab-item";
    return item.href ? (
      <Link key={item.label} href={item.href} className={cls} style={style} data-active={active} aria-current={active ? "page" : undefined} onClick={() => setMore(false)}>
        {inner}
      </Link>
    ) : (
      <button key={item.label} className={cls} style={style} onClick={() => go(item)} disabled={busy !== null}>
        {inner}
      </button>
    );
  };

  return (
    <div className="window" data-tutor={tutor ? "open" : "closed"}>
      <aside className="rail">
        <Link href="/" className="mb-6 flex items-center gap-2.5 px-2">
          <Logo size={28} />
          <span className="text-[18px] font-bold tracking-tight">Lingua</span>
        </Link>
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
          <Link href="/" className="min-[861px]:hidden" aria-label="Lingua home">
            <Logo size={28} />
          </Link>
          <div className="ml-auto flex items-center gap-1">
            <button ref={tutorButton} className="btn btn-sm mr-1 !pl-1.5" onClick={() => (tutor ? closeTutor() : setTutor(true))} aria-label="Ask the Latin tutor" aria-pressed={tutor}>
              <TutorMark size={26} />
              <span className="hidden sm:inline">Ask tutor</span>
            </button>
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
            <button onClick={dismiss} aria-label="Dismiss" className="opacity-60 hover:opacity-100">
              <X size={15} />
            </button>
          </div>
        )}
        <Palette open={palette} onClose={() => setPalette(false)} />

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
      {tutor && <Tutor onClose={closeTutor} draft={draft} />}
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
