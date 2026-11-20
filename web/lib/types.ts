/** Shapes returned by the Rust API. */

export type Phase =
  | "card" | "spot" | "answering" | "grading" | "self_grade" | "feedback"
  | "ask_waiting" | "fix" | "fix_done" | "probe" | "probe_done" | "summary";

export interface WordView {
  form: string;
  glue: boolean;
  /** The punctuation a modern edition puts after this word ("" for none). */
  after?: string;
  /** The dictionary form with its long vowels marked ("" when not known). */
  long?: string | null;
  gloss: string | null;
  lemma: string | null;
  parse: string | null;
  glossed: boolean;
  unsure?: boolean;
  new?: boolean;
  pos?: number;
}

export interface ExerciseView {
  source: "v" | "g";
  id: number;
  citation: string;
  /** The sentence before, when there is no more of the verse to show. */
  context: string | null;
  /** The rest of the verse, when the sentence is only part of one. The reference is the whole verse's. */
  verse?: { before: string[]; after: string[] } | null;
  difficulty: number;
  words: WordView[];
  /** When writing Latin: the English to put into Latin. */
  prompt: string | null;
  /** When writing Latin, once asked for: the dictionary forms the sentence needs. */
  bank: { lemma: string; long: string; gloss: string }[] | null;
  reference: string | null;
  skills: string[] | null;
  new_words: number;
  /** The text before and after the sentence on the page, as words that open freely. */
  lead: WordView[];
  trail: WordView[];
  /** The English of the sentence before, where showing it does not give this one away. */
  lead_english: string | null;
  /** New words whose meanings come with the sentence, at no cost. */
  given: { lemma: string; long: string; gloss: string }[];
}

/** Where a message points, when it tells the learner to go somewhere. */
export interface NoticeLink {
  label: string;
  href: string;
}

export interface GradeError {
  token_indices: number[];
  latin: string;
  learner_wrote: string;
  should_be: string;
  explanation: string;
  kind: string;
}

export interface Grade {
  score: number;
  verdict: string;
  errors: GradeError[];
  feedback: string;
  good_translation: string;
  from_memory_suspected: boolean;
}

export interface ProbeView {
  question: string;
  options: string[];
  word: number;
  chosen: number | null;
  correct: number | null;
}

export interface FixView {
  index: number;
  count: number;
  tokens: number[];
  latin: string;
  whole: boolean;
  typed: string | null;
  matched: boolean;
  /** False when there is only a whole-verse reference: compare by eye. */
  judged: boolean;
  expected: string | null;
}

export interface StepView {
  kind: "review" | "practise" | "drill" | "read" | "reread";
  title: string;
  reason: string;
  done: boolean;
}

export interface SummaryView {
  /** True for the placement check, whose result is a starting level and nothing else. */
  placed: boolean;
  average: number;
  scores: number[];
  start_level: number;
  level: number;
  level_label: string;
  /** The band the level alone falls in ("A2"), whatever vocabulary and grammar have yet to show. */
  level_band: string;
  cefr: Cefr;
  learned: string[];
  stored: { lemma: string; gloss: string }[];
  probes_right: number;
  probes_asked: number;
  next: StepView | null;
  offer: { title: string; reason: string } | null;
}

export interface SessionView {
  mode: string;
  label: string;
  target: number;
  done: number;
  phase: Phase;
  /** `intro` marks a construction explained on first meeting: its sentence follows the card. */
  card: { title: string; text: string; intro: boolean; example: { latin: string; citation: string; translation: string } | null } | null;
  exercise: ExerciseView | null;
  probe: ProbeView | null;
  note: { right: boolean; text: string } | null;
  answer: string;
  grade: Grade | null;
  self_score: number | null;
  applied: { before: number; after: number; learned: string[] } | null;
  qa: { q: string; a: string }[];
  fix: FixView | null;
  has_fixes: boolean;
  retry: boolean;
  gave_up: boolean;
  error: string | null;
  summary: SummaryView | null;
}

export interface PassageView {
  title: string;
  /** "again" is the last read-through, once the passage has been worked through. */
  phase: "reading" | "questions" | "checking" | "results" | "mark" | "again";
  /** `reference` is held back for a sentence that may still be translated. `asked` is true when a question was put about it. */
  sentences: { n: number; citation: string; words: WordView[]; reference: string | null; asked: boolean }[];
  questions: { question: string; sentence: number }[];
  /** The model answer and the comment come only with a right answer: otherwise they would give the sentence away. */
  results: { question: string; sentence: number; yours: string; model: string | null; result: "correct" | "partial" | "wrong"; comment: string | null }[];
  waiting: boolean;
  reread: boolean;
  /** Reading on: no questions, and the next passage follows this one. */
  free: boolean;
  lookups: number;
  /** Words the learner is not taken to know, with their meanings, given before the reading. */
  new_words: { lemma: string; long: string; gloss: string }[];
}

export interface TutorView {
  session: SessionView | null;
  passage: PassageView | null;
  notice: string | null;
  notice_link: NoticeLink | null;
  composing: boolean;
  ai: boolean;
  answer_mode: "typed" | "quick";
  /** How much is waiting for review. */
  due: number;
  /** First-time explanations already read. */
  seen: string[];
}

/** A CEFR-style estimate of reading level for the Vulgate New Testament. */
export interface Cefr {
  band: "Pre-A1" | "A1" | "A2" | "B1" | "B2";
  name: string;
  /** True until there is enough work to trust it. */
  provisional: boolean;
  /** How far through the band, 0 to 1. */
  progress: number;
  next: string | null;
  /** What is still missing for the next band. */
  needs: string[];
  /** True when vocabulary or grammar is holding the band below what the level alone would give. */
  held: boolean;
}

export interface TodayView {
  level: number;
  level_label: string;
  cefr: Cefr;
  plan: StepView[];
  all_done: boolean;
  streak: number;
  today: number;
  today_count: number;
  activity: [number, number][];
  year_total: number;
  steps_done: number;
  due: number;
  tracked_words: number;
  coverage: { known: number; total: number; of_text: number; shown: number; shown_of_text: number };
  active: { kind: "session" | "passage"; label: string; done?: number; target?: number } | null;
  notice: string | null;
  notice_link: NoticeLink | null;
  ai: boolean;
  /** True for a learner who has done nothing yet and has not been asked where to start. */
  welcome: boolean;
  placements: { title: string; detail: string; level: number }[];
}

export interface WordsView {
  now: number;
  due: number;
  words: { lemma: string; long: string; gloss: string; due: number; ivl: number; lapses: number; last_ts: number }[];
}

export type Status = "untested" | "weak" | "shaky" | "rusty" | "strong";

export interface SkillRow {
  id: string;
  name: string;
  group: string;
  tagged: boolean;
  card?: string;
  count?: number;
  status: Status;
  /** 0 to 100, cautious on thin evidence; null until there is any. */
  mastery: number | null;
  ok: number;
  bad: number;
  focus?: boolean;
  avoid?: boolean;
}

export interface SkillsView {
  recommended: { title: string; reason: string; tag: string; contrast: boolean } | null;
  contrasts: { id: string; name: string; count: number; card: string }[];
  skills: SkillRow[];
  ai: boolean;
}

export interface BookRow {
  id: number;
  name: string;
  chapters: number;
  sentences: number;
  selected: boolean;
  from: number;
  to: number;
  place: string | null;
  read: number;
  /** Average difficulty of the book's sentences, 0 to 100. */
  difficulty: number;
  /** How the book sits against the learner's level. */
  fit: "comfortable" | "a stretch" | "hard for now";
  /** True when only a small part of the book is in the corpus. */
  partial: boolean;
  finished: boolean;
}

export interface BooksView {
  label: string;
  sentences: number;
  last_book: number | null;
  /** The book to read next: the one in progress, or the easiest not yet finished. */
  recommended: number | null;
  reread_due: string | null;
  books: BookRow[];
}

export interface Milestone {
  kind: "passages" | "chapters" | "books" | "sentences" | "words" | "streak" | "level";
  title: string;
  goal: number;
  have: number;
  done: boolean;
}

export interface GrammarView {
  skills: (Pick<SkillRow, "id" | "name" | "group" | "tagged" | "status"> & {
    card: string;
    count: number;
    example: { citation: string; translation: string; words: WordView[] } | null;
  })[];
  contrasts: { id: string; name: string; card: string; a: string; b: string }[];
}

export interface ProgressView {
  streak: number;
  best_streak: number;
  /** The last twelve weeks, oldest first. */
  weeks: { sentences: number; passages: number }[];
  /** One entry for each day the app was opened: words shown and level on that day. */
  history: { day: number; words: number; level: number }[];
  today: number;
  reading: { passages: number; chapters: number; chapters_total: number; finished: string[]; sentences: number };
  milestones: Milestone[];
  level: number;
  level_label: string;
  cefr: Cefr;
  attempts: number;
  coverage: { known: number; total: number; of_text: number; shown: number; shown_of_text: number };
  tracked_words: number;
  recent_scores: number[];
  statuses: Partial<Record<Status, number>>;
  skills: SkillRow[];
  week: {
    sentences: number;
    passages: number;
    average: number | null;
    days: number;
    words_learned: number;
    words_stored: number;
    checks: number;
    checks_right: number;
    focus: { title: string; reason: string } | null;
  };
}

export interface SettingsView {
  session_length: number;
  passage_length: number;
  passages_per_day: number;
  practice_goal: number;
  answer_mode: "typed" | "quick";
  /** Whether a construction is explained the first time a sentence brings it. */
  explain_new: boolean;
  level: number;
  level_label: string;
  cefr: Cefr;
  /** How the Latin is set, as last saved to the account; null if never chosen. */
  reading: import("@/lib/reading").ReadingPrefs | null;
  /** The daily reminder by email. `available` is false when the server has no mail service. */
  reminder: { on: boolean; hour: number; email: string; available: boolean };
  ai: boolean;
  focus: string[];
  avoid: string[];
}

export type Action =
  | { type: "practise" | "review" | "warmup" | "recommended" | "reread" | "placement" | "write" | "word_bank" }
  | { type: "step"; index?: number }
  | { type: "seen"; guide: "reading" | "sentence" | "write" }
  | { type: "drill"; skill: string }
  | { type: "contrast"; id: string }
  | { type: "word"; text: string }
  | { type: "read" | "read_on"; book_id: number | null }
  | { type: "read_sentences"; book_id: number }
  | { type: "compose"; topic: string }
  | { type: "focus_text"; text: string }
  | { type: "card_continue" | "reveal" | "give_up" | "skip" | "cancel_wait" | "next" | "retry" | "fix_next" | "fix_skip" | "probe_next" | "end" | "continue" | "close" }
  | { type: "spot" | "probe"; choice: number }
  | { type: "gloss" | "parse" | "unsure"; word: number }
  | { type: "answer" | "fix"; text: string }
  | { type: "rate"; rating: number; missed: number[] }
  | { type: "ask"; question: string }
  | { type: "p_gloss" | "p_parse"; pos: number }
  | { type: "p_proceed" | "p_done" }
  | { type: "p_finish"; unsure: number[] }
  | { type: "p_answers"; answers: string[] }
  | { type: "p_mark"; sentences: number[] };

export interface TutorSource {
  n: number;
  citation: string;
  latin: string;
  translation: string | null;
}

export interface TutorTurn {
  id: number;
  helpful: boolean | null;
  q: string;
  a: string;
  sources: TutorSource[];
  offers: { label: string; action: Action }[];
}

export interface TutorChat {
  turns: TutorTurn[];
  suggestions: string[];
  ai: boolean;
  /** Tutor requests left today. */
  remaining: number;
  /** What the tutor can see, and whether it will only give hints. */
  context: { label: string | null; hints_only: boolean };
}
