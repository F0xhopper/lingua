"use client";

import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";
import { Latin } from "@/components/latin";
import { StatusMark } from "@/components/ornaments";
import { Card, ErrorNote, PageHeader, Skeleton } from "@/components/ui";
import { useReading } from "@/lib/hooks";
import { ADJECTIVES, CASES, NOUNS, PERSONAL, PERSONAL_CASES, PERSONS, PRONOUNS, unmarked, VERBS, type GenderTable } from "@/lib/paradigms";
import { TONE, toneVars } from "@/lib/tones";
import { useResource, useTutor } from "@/lib/tutor";
import type { Action, GrammarView } from "@/lib/types";

const SECTIONS = [
  { id: "nouns", label: "Nouns" },
  { id: "adjectives", label: "Adjectives" },
  { id: "pronouns", label: "Pronouns" },
  { id: "verbs", label: "Verbs" },
  { id: "constructions", label: "Constructions" },
  { id: "pairs", label: "Confusable pairs" },
];

/** Singular and plural of a word that changes for gender: one row a case, one column a gender. */
function Genders({ t, show }: { t: GenderTable; show: (s: string) => string }) {
  const block = (title: string, rows: string[][]) => (
    <table className="forms">
      <thead>
        <tr>
          <th scope="col">{title}</th>
          <th scope="col">m.</th>
          <th scope="col">f.</th>
          <th scope="col">n.</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r, i) => (
          <tr key={i}>
            <th scope="row">{t.rows[i]}</th>
            {r.length === 1 ? (
              <td colSpan={3} lang="la">{show(r[0])}</td>
            ) : (
              r.map((f, j) => (
                <td key={j} lang="la">
                  {show(f)}
                </td>
              ))
            )}
          </tr>
        ))}
      </tbody>
    </table>
  );
  return (
    <Card left={<span lang="la" className="serif text-[17px] italic">{show(t.title)}</span>} right={t.meaning}>
      <div className="card-body">
        <div className="grid gap-5 md:grid-cols-2">
          <div className="overflow-x-auto">{block("Singular", t.singular)}</div>
          <div className="overflow-x-auto">{block("Plural", t.plural)}</div>
        </div>
        <p className="mt-3 text-[13px] text-muted">{t.note}</p>
      </div>
    </Card>
  );
}

export default function GrammarPage() {
  const router = useRouter();
  const { act, busy } = useTutor();
  const { data, error, reload } = useResource<GrammarView>("/grammar");
  const { reading } = useReading();
  // Long marks matter most in a table of endings, so they can be switched here whatever the setting.
  const [marks, setMarks] = useState<boolean | null>(null);
  const long = marks ?? reading.macrons === "on";
  const show = (s: string) => (long ? s : unmarked(s));
  const [verb, setVerb] = useState(VERBS[0].id);
  const v = VERBS.find((x) => x.id === verb) ?? VERBS[0];
  const working = busy !== null;

  const start = async (action: Action) => {
    const view = await act(action);
    if (view?.session) router.push("/session");
  };
  const ask = (question: string) => window.dispatchEvent(new CustomEvent("lingua:tutor", { detail: { question } }));

  // A link to one construction (from a drill, or from Practise) opens at it.
  const ready = Boolean(data);
  useEffect(() => {
    const id = decodeURIComponent(window.location.hash.slice(1));
    if (!id || !ready) return;
    const el = document.getElementById(id);
    if (!el) return;
    el.scrollIntoView({ block: "start" });
    el.classList.add("flash");
    const t = window.setTimeout(() => el.classList.remove("flash"), 2200);
    return () => window.clearTimeout(t);
  }, [ready]);

  const groups = data ? [...new Set(data.skills.map((s) => s.group))] : [];

  return (
    <div className="page page-wide rise">
      <PageHeader title="Grammar">
        The forms in tables, and every construction the tutor tracks, each explained with an example from the text. Something to look things up in, not to work through.
      </PageHeader>

      <div className="mb-6 flex flex-wrap items-center gap-x-4 gap-y-2">
        <nav className="flex flex-wrap gap-1.5" aria-label="Sections of the grammar">
          {SECTIONS.map((s) => (
            <a key={s.id} href={`#${s.id}`} className="chip transition-colors hover:text-fg">
              {s.label}
            </a>
          ))}
        </nav>
        <label className="ml-auto flex cursor-pointer items-center gap-2 text-[13px] text-muted">
          <input type="checkbox" checked={long} onChange={(e) => setMarks(e.target.checked)} className="accent-[var(--primary)]" />
          Mark long vowels
        </label>
      </div>

      <h2 className="section" id="nouns">Nouns</h2>
      <p className="section-note">Five patterns of endings. Which one a noun follows shows in its genitive, which is why a dictionary gives it: terra, terrae; rēx, rēgis.</p>
      <div className="grid gap-4 md:grid-cols-2">
        {NOUNS.map((n) => (
          <Card key={n.title} left={n.title} right={<><span lang="la" className="serif italic">{show(n.word)}</span>, {n.meaning}</>}>
            <div className="card-body">
              <table className="forms">
                <thead>
                  <tr>
                    <th scope="col"><span className="sr-only">Case</span></th>
                    <th scope="col">Singular</th>
                    <th scope="col">Plural</th>
                  </tr>
                </thead>
                <tbody>
                  {CASES.map((c, i) => (
                    <tr key={c}>
                      <th scope="row">{c}</th>
                      <td lang="la">{show(n.singular[i])}</td>
                      <td lang="la">{show(n.plural[i])}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              <p className="mt-3 text-[13px] text-muted">{n.note}</p>
            </div>
          </Card>
        ))}
      </div>

      <h2 className="section" id="adjectives">Adjectives</h2>
      <p className="section-note">An adjective takes the case, number and gender of its noun, but keeps its own pattern of endings: in omnī terrā, in every land.</p>
      <div className="space-y-4">
        {ADJECTIVES.map((t) => (
          <Genders key={t.title} t={t} show={show} />
        ))}
      </div>

      <h2 className="section" id="pronouns">Pronouns</h2>
      <p className="section-note">Among the commonest words in the text. Their genitive in -ius and dative in -ī are the same for all three genders.</p>
      <div className="space-y-4">
        <Card left="Personal pronouns">
          <div className="card-body grid gap-5 md:grid-cols-3">
            {PERSONAL.map((p) => (
              <div key={p.title} className="overflow-x-auto">
                <table className="forms">
                  <thead>
                    <tr>
                      <th scope="col">{p.meaning}</th>
                      <th scope="col">Sg.</th>
                      <th scope="col">Pl.</th>
                    </tr>
                  </thead>
                  <tbody>
                    {PERSONAL_CASES.map((c, i) => (
                      <tr key={c}>
                        <th scope="row">{c}</th>
                        <td lang="la">{show(p.singular[i])}</td>
                        <td lang="la">{show(p.plural[i])}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ))}
          </div>
        </Card>
        {PRONOUNS.map((t) => (
          <Genders key={t.title} t={t} show={show} />
        ))}
      </div>

      <h2 className="section" id="verbs">Verbs</h2>
      <p className="section-note">
        A verb&rsquo;s four dictionary forms give its stems: the present (mitt-), the perfect (mīs-) and the participle (miss-). Every form is one of those stems with an ending.
      </p>
      <div className="mb-3 inline-flex max-w-full flex-wrap rounded-2xl bg-raised p-1" role="radiogroup" aria-label="Which verb">
        {VERBS.map((x) => (
          <button
            key={x.id}
            role="radio"
            aria-checked={x.id === verb}
            className="h-8 rounded-full px-3.5 text-[13px] transition-colors"
            style={x.id === verb ? { background: "var(--primary)", color: "var(--ink)" } : { color: "var(--muted)" }}
            onClick={() => setVerb(x.id)}
          >
            <span lang="la">{show(x.title.split(": ").pop()!)}</span>
          </button>
        ))}
      </div>
      <Card left={<><span lang="la" className="serif text-[17px] italic">{show(v.parts)}</span></>} right={v.meaning}>
        <div className="card-body">
          <p className="mb-4 text-[13px] text-muted">{v.note}</p>
          {v.groups.map((g) => (
            <div key={g.title} className="mb-5">
              <div className="label mb-2">{g.title}</div>
              <div className="grid gap-x-6 gap-y-4 sm:grid-cols-2 lg:grid-cols-3">
                {g.tenses.map((t) => (
                  <table key={t.name} className="forms">
                    <thead>
                      <tr>
                        <th scope="col" colSpan={2}>
                          {t.name} <span className="font-normal normal-case tracking-normal text-faint">· {t.sense}</span>
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {t.forms.map((f, i) => (
                        <tr key={i}>
                          <th scope="row">{PERSONS[i]}</th>
                          <td lang="la">{show(f)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                ))}
              </div>
            </div>
          ))}
          <div className="label mb-2">Forms that do not change for person</div>
          <table className="forms">
            <tbody>
              {v.others.map((o) => (
                <tr key={o.name}>
                  <th scope="row">{o.name}</th>
                  <td lang="la">{show(o.form)}</td>
                  <td className="!font-sans !text-[13px] text-muted">{o.sense}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Card>

      <h2 className="section" id="constructions">Constructions</h2>
      <p className="section-note">What the tutor tracks as you read, with how each stands for you. Tap a word of an example for its meaning and parse.</p>
      {error && <ErrorNote message={error} retry={reload} />}
      {!data && !error && <Skeleton rows={5} />}
      {data && (
        <div className="space-y-4">
          {groups.map((g) => (
            <Card key={g} left={g}>
              <div>
                {data.skills
                  .filter((s) => s.group === g)
                  .map((s) => (
                    <article key={s.id} id={s.id} className="row cited !block !py-4" style={toneVars(TONE.drill)}>
                      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                        <span className="text-muted" title={s.status}>
                          <StatusMark status={s.status} />
                        </span>
                        <h3 className="text-[15.5px] font-semibold">{s.name}</h3>
                        <span className="text-[12px] text-faint">{s.status}</span>
                        <span className="ml-auto flex gap-1.5">
                          <button className="btn btn-sm btn-quiet" onClick={() => ask(`Explain ${s.name.toLowerCase()} in Latin, with two examples from the Vulgate.`)}>
                            Ask tutor
                          </button>
                          {s.tagged && (
                            <button className="btn btn-sm" onClick={() => start({ type: "drill", skill: s.id })} disabled={working || s.count === 0} aria-label={`Drill ${s.name}`}>
                              Drill
                            </button>
                          )}
                        </span>
                      </div>
                      <p className="prose mt-1.5 max-w-[68ch] text-[14px] text-muted">{s.card}</p>
                      {s.example && (
                        <div className="leaf leaf-sm mt-3">
                          <div className="label mb-1">{s.example.citation}</div>
                          <Latin small words={s.example.words} />
                          <p className="mt-1.5 text-[13px] text-muted">{s.example.translation}</p>
                        </div>
                      )}
                    </article>
                  ))}
              </div>
            </Card>
          ))}

          <h2 className="section" id="pairs">Confusable pairs</h2>
          <p className="section-note">Forms that look alike and mean different things. Each can be drilled with the two mixed together.</p>
          <Card>
            <div>
              {data.contrasts.map((c) => (
                <article key={c.id} id={c.id} className="row cited !block !py-4">
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                    <h3 className="text-[15.5px] font-semibold">{c.name}</h3>
                    <span className="text-[12px] text-faint">
                      {c.a} · {c.b}
                    </span>
                    <button className="btn btn-sm ml-auto" onClick={() => start({ type: "contrast", id: c.id })} disabled={working} aria-label={`Drill ${c.name}`}>
                      Drill
                    </button>
                  </div>
                  <p className="prose mt-1.5 max-w-[68ch] text-[14px] text-muted">{c.card}</p>
                </article>
              ))}
            </div>
          </Card>
        </div>
      )}
    </div>
  );
}
