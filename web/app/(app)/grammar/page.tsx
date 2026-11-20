"use client";

import { useRouter } from "next/navigation";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Latin } from "@/components/latin";
import { StatusMark } from "@/components/ornaments";
import { Card, ErrorNote, PageHeader, Skeleton } from "@/components/ui";
import { useReading } from "@/lib/hooks";
import {
  ADJECTIVES,
  CASE_USES,
  CASES,
  COMPARISON,
  LITTLE_WORDS,
  MORE_PRONOUNS,
  NOUNS,
  NUMBER_NOTES,
  NUMBERS,
  ODD_NOUNS,
  PERSONAL,
  PERSONAL_CASES,
  PERSONS,
  PREPOSITIONS,
  PRONOUNS,
  unmarked,
  VERBS,
  type GenderTable,
  type Tense,
  type WordList,
} from "@/lib/paradigms";
import { useResource, useTutor } from "@/lib/tutor";
import type { Action, GrammarView } from "@/lib/types";

const SECTIONS = [
  { id: "cases", label: "Cases", note: "What each case is for. Every noun, adjective and pronoun is in one of these six, and the case says what the word is doing in the sentence." },
  { id: "nouns", label: "Nouns", note: "Five patterns of endings. Which one a noun follows shows in its genitive, which is why a dictionary gives it: terra, terrae; rēx, rēgis." },
  { id: "adjectives", label: "Adjectives", note: "An adjective takes the case, number and gender of its noun, but keeps its own pattern of endings: in omnī terrā, in every land." },
  { id: "pronouns", label: "Pronouns", note: "Among the commonest words in the text. Their genitive in -īus and dative in -ī are the same for all three genders." },
  { id: "verbs", label: "Verbs", note: "A verb’s dictionary forms give its stems: the present (mitt-), the perfect (mīs-) and the participle (miss-). Every form is one of those stems with an ending." },
  { id: "prepositions", label: "Prepositions", note: "Each takes a fixed case. Read the preposition for the sense and let the case go." },
  { id: "words", label: "Little words", note: "The words that join clauses and ask questions. They are short, very common, and carry the logic of a sentence." },
  { id: "numbers", label: "Numbers", note: "Counting, and placing in order." },
  { id: "constructions", label: "Constructions", note: "What the tutor tracks as you read, with how each stands for you. Tap a word of an example for its meaning and parse." },
  { id: "pairs", label: "Confusable pairs", note: "Forms that look alike and mean different things. Each can be drilled with the two mixed together." },
] as const;
type Section = (typeof SECTIONS)[number]["id"];

type Show = (s: string) => string;

/** A table of forms inside its own scrolling box, so a wide one never pushes the page sideways. */
function Forms({ children, wide }: { children: ReactNode; wide?: boolean }) {
  return (
    <div className="forms-box">
      <table className={`forms ${wide ? "forms-wide" : ""}`}>{children}</table>
    </div>
  );
}

/** Singular and plural of a word that changes for gender: one row a case, one column a gender. */
function Genders({ t, show }: { t: GenderTable; show: Show }) {
  const block = (title: string, rows: string[][]) => (
    <Forms>
      <colgroup>
        <col className="w-[31%]" />
        <col className="w-[23%]" />
        <col className="w-[23%]" />
        <col className="w-[23%]" />
      </colgroup>
      <thead>
        <tr>
          <th scope="col">{title}</th>
          <th scope="col">Masc.</th>
          <th scope="col">Fem.</th>
          <th scope="col">Neut.</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r, i) => (
          <tr key={i}>
            <th scope="row">{t.rows[i]}</th>
            {r.length === 1 ? (
              // One form for all three genders: set across them, so it does not read as masculine only.
              <td colSpan={3} lang="la">
                {show(r[0])}
              </td>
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
    </Forms>
  );
  return (
    <Card left={<span lang="la" className="serif text-[18px] italic">{show(t.title)}</span>} right={t.meaning}>
      <div className="card-body">
        <div className="grid gap-x-8 gap-y-5 lg:grid-cols-2">
          {block("Singular", t.singular)}
          {block("Plural", t.plural)}
        </div>
        <p className="forms-note">{t.note}</p>
      </div>
    </Card>
  );
}

/** A list of words or phrases with what they mean. */
function Words({ l, show }: { l: WordList; show: Show }) {
  return (
    <Card left={l.title}>
      <div className="card-body">
        {l.note && <p className="forms-note !mt-0 mb-3">{l.note}</p>}
        <dl className="entries">
          {l.entries.map((e) => (
            <div key={e.latin}>
              <dt lang="la">{show(e.latin)}</dt>
              <dd>
                {e.english}
                {e.note && <span className="entry-note">{show(e.note)}</span>}
              </dd>
            </div>
          ))}
        </dl>
      </div>
    </Card>
  );
}

/** The tenses of one mood side by side: a row for each person, a column for each tense. */
function Tenses({ title, tenses, show }: { title: string; tenses: Tense[]; show: Show }) {
  return (
    <div className="mb-6">
      <div className="label mb-2">{title}</div>
      <Forms wide>
        <thead>
          <tr>
            <th scope="col">
              <span className="sr-only">Person</span>
            </th>
            {tenses.map((t) => (
              <th key={t.name} scope="col">
                {t.name}
                <span className="forms-sense">{t.sense}</span>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {PERSONS.map((p, i) => (
            <tr key={p}>
              <th scope="row">{p}</th>
              {tenses.map((t) => (
                <td key={t.name} lang="la">
                  {show(t.forms[i]).replace("·", " ")}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </Forms>
    </div>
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
  const show: Show = (s) => (long ? s : unmarked(s));
  const [section, setSection] = useState<Section>("cases");
  const [verb, setVerb] = useState(VERBS[0].id);
  const v = VERBS.find((x) => x.id === verb) ?? VERBS[0];
  const working = busy !== null;
  const current = SECTIONS.find((s) => s.id === section)!;

  const start = async (action: Action) => {
    const view = await act(action);
    if (view?.session) router.push("/session");
  };
  const ask = (question: string) => window.dispatchEvent(new CustomEvent("lingua:tutor", { detail: { question } }));

  // The address names the section, or one construction within it, so a link from a drill
  // or from Practise opens at the right place.
  const follow = useCallback(() => {
    const id = decodeURIComponent(window.location.hash.slice(1));
    if (!id) return;
    if (SECTIONS.some((s) => s.id === id)) return setSection(id as Section);
    const verbId = VERBS.find((x) => x.id === id)?.id;
    if (verbId) {
      setVerb(verbId);
      return setSection("verbs");
    }
    const inPairs = data?.contrasts.some((c) => c.id === id);
    const inSkills = data?.skills.some((s) => s.id === id);
    if (!inPairs && !inSkills) return;
    setSection(inPairs ? "pairs" : "constructions");
    // Once the section is drawn, bring the entry into view and mark it.
    window.setTimeout(() => {
      const el = document.getElementById(id);
      if (!el) return;
      el.scrollIntoView({ block: "start" });
      el.classList.add("flash");
      window.setTimeout(() => el.classList.remove("flash"), 2200);
    }, 60);
  }, [data]);
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the address is only known in the browser
    follow();
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  }, [follow]);

  const go = (id: Section) => {
    setSection(id);
    window.history.replaceState(null, "", `#${id}`);
    document.getElementById("main")?.scrollTo({ top: 0 });
  };

  const groups = data ? [...new Set(data.skills.map((s) => s.group))] : [];

  return (
    <div className="page page-wide rise">
      <PageHeader title="Grammar">A reference to look things up in: the forms in tables, the small words, and every construction the tutor tracks, each with an example from the text.</PageHeader>

      <div className="tabs" role="tablist" aria-label="Sections of the grammar">
        {SECTIONS.map((s) => (
          <button key={s.id} role="tab" aria-selected={s.id === section} className="tab" onClick={() => go(s.id)}>
            {s.label}
          </button>
        ))}
      </div>

      <div className="mb-5 mt-5 flex flex-wrap items-start justify-between gap-x-6 gap-y-3">
        <div>
          <h2 className="text-[21px] font-semibold tracking-tight">{current.label}</h2>
          <p className="mt-1 max-w-[62ch] text-[13.5px] text-muted">{show(current.note)}</p>
        </div>
        {section !== "constructions" && section !== "pairs" && (
          <label className="flex flex-none cursor-pointer items-center gap-2 pt-1 text-[13px] text-muted">
            <input type="checkbox" checked={long} onChange={(e) => setMarks(e.target.checked)} className="accent-[var(--primary)]" />
            Mark long vowels
          </label>
        )}
      </div>

      <div role="tabpanel" aria-label={current.label} className="space-y-4">
        {section === "cases" && (
          <div className="grid gap-4 lg:grid-cols-2">
            {CASE_USES.map((l) => (
              <Words key={l.title} l={l} show={show} />
            ))}
          </div>
        )}

        {section === "nouns" && (
          <>
            <div className="grid gap-4 md:grid-cols-2">
              {NOUNS.map((n) => (
                <Card key={n.title} left={n.title} right={<><span lang="la" className="serif text-[15px] italic">{show(n.word)}</span> · {n.meaning}</>}>
                  <div className="card-body">
                    <Forms>
                      <colgroup>
                        <col className="w-[34%]" />
                        <col className="w-[33%]" />
                        <col className="w-[33%]" />
                      </colgroup>
                      <thead>
                        <tr>
                          <th scope="col">
                            <span className="sr-only">Case</span>
                          </th>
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
                    </Forms>
                    <p className="forms-note">{n.note}</p>
                  </div>
                </Card>
              ))}
            </div>
            <Words l={ODD_NOUNS} show={show} />
          </>
        )}

        {section === "adjectives" && (
          <>
            {ADJECTIVES.map((t) => (
              <Genders key={t.title} t={t} show={show} />
            ))}
            {COMPARISON.map((c) => (
              <Card key={c.title} left={c.title}>
                <div className="card-body">
                  <Forms>
                    <colgroup>
                      <col className="w-[22%]" />
                      <col className="w-[24%]" />
                      <col className="w-[28%]" />
                      <col className="w-[26%]" />
                    </colgroup>
                    <thead>
                      <tr>
                        {c.head.map((h, i) => (
                          <th key={i} scope="col">
                            {h || <span className="sr-only">Meaning</span>}
                          </th>
                        ))}
                      </tr>
                    </thead>
                    <tbody>
                      {c.rows.map((r) => (
                        <tr key={r[0]}>
                          <th scope="row">{r[0]}</th>
                          {r.slice(1).map((f, i) => (
                            <td key={i} lang="la">
                              {show(f)}
                            </td>
                          ))}
                        </tr>
                      ))}
                    </tbody>
                  </Forms>
                  <p className="forms-note">{c.note}</p>
                </div>
              </Card>
            ))}
          </>
        )}

        {section === "pronouns" && (
          <>
            <Card left="Personal pronouns" right="No genders">
              <div className="card-body">
                <div className="grid gap-x-8 gap-y-5 md:grid-cols-3">
                  {PERSONAL.map((p) => (
                    <Forms key={p.title}>
                      <colgroup>
                        <col className="w-[40%]" />
                        <col className="w-[24%]" />
                        <col className="w-[36%]" />
                      </colgroup>
                      <thead>
                        <tr>
                          <th scope="col" lang="la" className="!normal-case !tracking-normal">
                            <span className="serif text-[15px] italic">{show(p.title)}</span>
                          </th>
                          <th scope="col">Sing.</th>
                          <th scope="col">Plur.</th>
                        </tr>
                      </thead>
                      <tbody>
                        {PERSONAL_CASES.map((c, i) => (
                          <tr key={c}>
                            <th scope="row">{c}</th>
                            <td lang="la">{show(p.singular[i])}</td>
                            <td lang="la">{show(p.plural[i]).replace("/", " / ")}</td>
                          </tr>
                        ))}
                      </tbody>
                    </Forms>
                  ))}
                </div>
                <p className="forms-note">I and we; you, one or several; and sē, himself, herself, themselves, which refers back to the subject of its own clause and has no nominative. There is no pronoun for &lsquo;he&rsquo; as such: is, hic and ille do that work.</p>
              </div>
            </Card>
            {PRONOUNS.map((t) => (
              <Genders key={t.title} t={t} show={show} />
            ))}
            <Words l={MORE_PRONOUNS} show={show} />
          </>
        )}

        {section === "verbs" && (
          <>
            <div className="flex flex-wrap gap-1.5" role="radiogroup" aria-label="Which verb">
              {VERBS.map((x) => (
                <button key={x.id} role="radio" aria-checked={x.id === verb} className="pill" onClick={() => setVerb(x.id)}>
                  {x.title.includes(": ") && <span className="pill-kind">{x.title.split(/[ :]/)[0]}</span>}
                  <span lang="la" className="serif text-[16px] italic">
                    {show(x.title.split(": ").pop()!)}
                  </span>
                </button>
              ))}
            </div>
            <Card left={<span lang="la" className="serif text-[18px] italic">{show(v.parts)}</span>} right={v.meaning}>
              <div className="card-body">
                <p className="forms-note !mt-0 mb-5">{show(v.note)}</p>
                {v.groups.map((g) => (
                  <Tenses key={g.title} title={g.title} tenses={g.tenses} show={show} />
                ))}
                <div className="label mb-2">Forms that do not change for person</div>
                <dl className="entries">
                  {v.others.map((o) => (
                    <div key={o.name}>
                      <dt lang="la">{show(o.form)}</dt>
                      <dd>
                        {o.name}
                        <span className="entry-note">{o.sense}</span>
                      </dd>
                    </div>
                  ))}
                </dl>
              </div>
            </Card>
          </>
        )}

        {section === "prepositions" && (
          <div className="grid gap-4 lg:grid-cols-2">
            {PREPOSITIONS.map((l, i) => (
              <div key={l.title} className={i === 0 ? "lg:row-span-2" : ""}>
                <Words l={l} show={show} />
              </div>
            ))}
          </div>
        )}

        {section === "words" && (
          <div className="grid gap-4 lg:grid-cols-2">
            {LITTLE_WORDS.map((l) => (
              <Words key={l.title} l={l} show={show} />
            ))}
          </div>
        )}

        {section === "numbers" && (
          <div className="grid gap-4 lg:grid-cols-2">
            <Card left="Cardinals and ordinals" right="one, first">
              <div className="card-body">
                <Forms>
                  <colgroup>
                    <col className="w-[12%]" />
                    <col className="w-[14%]" />
                    <col className="w-[40%]" />
                    <col className="w-[34%]" />
                  </colgroup>
                  <thead>
                    <tr>
                      <th scope="col">
                        <span className="sr-only">Number</span>
                      </th>
                      <th scope="col">
                        <span className="sr-only">Roman</span>
                      </th>
                      <th scope="col">How many</th>
                      <th scope="col">Which in order</th>
                    </tr>
                  </thead>
                  <tbody>
                    {NUMBERS.map((n) => (
                      <tr key={n.n}>
                        <th scope="row" className="num">
                          {n.n}
                        </th>
                        <th scope="row">{n.roman}</th>
                        <td lang="la">{show(n.cardinal)}</td>
                        <td lang="la">{show(n.ordinal)}</td>
                      </tr>
                    ))}
                  </tbody>
                </Forms>
              </div>
            </Card>
            <Words l={NUMBER_NOTES} show={show} />
          </div>
        )}

        {(section === "constructions" || section === "pairs") && error && <ErrorNote message={error} retry={reload} />}
        {(section === "constructions" || section === "pairs") && !data && !error && <Skeleton rows={5} />}

        {section === "constructions" &&
          data &&
          groups.map((g) => (
            <Card key={g} left={g}>
              <div>
                {data.skills
                  .filter((s) => s.group === g)
                  .map((s) => (
                    <article key={s.id} id={s.id} className="entry cited">
                      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                        <h3 className="text-[15.5px] font-semibold">{s.name}</h3>
                        <span className="chip" title="How this stands for you">
                          <StatusMark status={s.status} /> {s.status}
                        </span>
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
                      <p className="mt-2 max-w-[68ch] text-[14px] leading-relaxed text-muted">{s.card}</p>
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

        {section === "pairs" && data && (
          <Card>
            <div>
              {data.contrasts.map((c) => (
                <article key={c.id} id={c.id} className="entry cited">
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                    <h3 className="text-[15.5px] font-semibold">{c.name}</h3>
                    <span className="text-[12.5px] text-faint">
                      {c.a} · {c.b}
                    </span>
                    <button className="btn btn-sm ml-auto" onClick={() => start({ type: "contrast", id: c.id })} disabled={working} aria-label={`Drill ${c.name}`}>
                      Drill
                    </button>
                  </div>
                  <p className="mt-2 max-w-[68ch] text-[14px] leading-relaxed text-muted">{c.card}</p>
                </article>
              ))}
            </div>
          </Card>
        )}
      </div>
    </div>
  );
}
