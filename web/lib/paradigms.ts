/**
 * The tables of forms in the grammar reference. Long vowels are marked here and taken off
 * for display when the reader prefers plain text. Cases run in the order British grammars
 * use: nominative, vocative, accusative, genitive, dative, ablative.
 */

export const CASES = ["Nominative", "Vocative", "Accusative", "Genitive", "Dative", "Ablative"] as const;
export const PERSONS = ["I", "you (sg.)", "he, she, it", "we", "you (pl.)", "they"] as const;

/** The same text with no long marks. */
export function unmarked(s: string): string {
  return s.normalize("NFD").replace(/̄/g, "").normalize("NFC");
}

export interface NounTable {
  title: string;
  /** The word used, and what it means. */
  word: string;
  meaning: string;
  note: string;
  singular: string[];
  plural: string[];
}

const noun = (title: string, word: string, meaning: string, note: string, singular: string, plural: string): NounTable => ({ title, word, meaning, note, singular: singular.split(" "), plural: plural.split(" ") });

export const NOUNS: NounTable[] = [
  noun("First declension", "terra", "earth, land", "Nearly all feminine. The ablative singular differs from the nominative only in its long ā.", "terra terra terram terrae terrae terrā", "terrae terrae terrās terrārum terrīs terrīs"),
  noun("Second declension, masculine", "dominus", "lord, master", "The only common nouns with a vocative of their own: domine. Nouns in -ius have -ī (fīlī).", "dominus domine dominum dominī dominō dominō", "dominī dominī dominōs dominōrum dominīs dominīs"),
  noun("Second declension, neuter", "verbum", "word", "In every neuter the nominative and accusative are alike, and in the plural they end in -a.", "verbum verbum verbum verbī verbō verbō", "verba verba verba verbōrum verbīs verbīs"),
  noun("Third declension", "rēx", "king", "The stem shows in the genitive (rēg-is), which is why a dictionary gives it. Some have -ium in the genitive plural (cīvium).", "rēx rēx rēgem rēgis rēgī rēge", "rēgēs rēgēs rēgēs rēgum rēgibus rēgibus"),
  noun("Third declension, neuter", "nōmen", "name", "Neuter again: nominative and accusative alike, plural in -a.", "nōmen nōmen nōmen nōminis nōminī nōmine", "nōmina nōmina nōmina nōminum nōminibus nōminibus"),
  noun("Fourth declension", "spīritus", "spirit, breath", "Mostly masculine. The long ū of the genitive singular and of the plural is all that separates them from the nominative.", "spīritus spīritus spīritum spīritūs spīrituī spīritū", "spīritūs spīritūs spīritūs spīrituum spīritibus spīritibus"),
  noun("Fifth declension", "diēs", "day", "Few nouns, but common ones: diēs, rēs, fidēs, spēs.", "diēs diēs diem diēī diēī diē", "diēs diēs diēs diērum diēbus diēbus"),
];

export interface GenderTable {
  title: string;
  meaning: string;
  note: string;
  /** Case names for the rows (pronouns have no vocative). */
  rows: string[];
  /** Each row: masculine, feminine, neuter. A single form stands for all three. */
  singular: string[][];
  plural: string[][];
}

const rows = (s: string) => s.split(" | ").map((r) => r.split(" "));
const NO_VOC = ["Nominative", "Accusative", "Genitive", "Dative", "Ablative"];

export const ADJECTIVES: GenderTable[] = [
  {
    title: "bonus, bona, bonum",
    meaning: "good",
    note: "Masculine and neuter go like the second declension, feminine like the first. Most adjectives in the text are of this kind, and so are perfect participles (missus, -a, -um).",
    rows: [...CASES],
    singular: rows("bonus bona bonum | bone bona bonum | bonum bonam bonum | bonī bonae bonī | bonō bonae bonō | bonō bonā bonō"),
    plural: rows("bonī bonae bona | bonī bonae bona | bonōs bonās bona | bonōrum bonārum bonōrum | bonīs | bonīs"),
  },
  {
    title: "omnis, omne",
    meaning: "all, every",
    note: "Third-declension adjectives: masculine and feminine share their forms, and the ablative singular is in -ī. Present participles (dīcēns, dīcentis) go the same way, with ablative -e.",
    rows: [...CASES],
    singular: rows("omnis omnis omne | omnis omnis omne | omnem omnem omne | omnis | omnī | omnī"),
    plural: rows("omnēs omnēs omnia | omnēs omnēs omnia | omnēs omnēs omnia | omnium | omnibus | omnibus"),
  },
];

export const PRONOUNS: GenderTable[] = [
  {
    title: "is, ea, id",
    meaning: "he, she, it; that",
    note: "The ordinary word for him, her, it and them. Eius is 'his, her, its' of someone other than the subject; for the subject's own, Latin uses suus.",
    rows: NO_VOC,
    singular: rows("is ea id | eum eam id | eius | eī | eō eā eō"),
    plural: rows("eī eae ea | eōs eās ea | eōrum eārum eōrum | eīs | eīs"),
  },
  {
    title: "hic, haec, hoc",
    meaning: "this; he, she, it",
    note: "Points to what is near, or to what has just been said.",
    rows: NO_VOC,
    singular: rows("hic haec hoc | hunc hanc hoc | huius | huic | hōc hāc hōc"),
    plural: rows("hī hae haec | hōs hās haec | hōrum hārum hōrum | hīs | hīs"),
  },
  {
    title: "ille, illa, illud",
    meaning: "that; he, she, it",
    note: "Points further off. In the Vulgate it often does the work of a plain 'he' or even 'the'. Ipse and iste go the same way.",
    rows: NO_VOC,
    singular: rows("ille illa illud | illum illam illud | illīus | illī | illō illā illō"),
    plural: rows("illī illae illa | illōs illās illa | illōrum illārum illōrum | illīs | illīs"),
  },
  {
    title: "quī, quae, quod",
    meaning: "who, which, that",
    note: "The relative. It takes its gender and number from the word it refers to, and its case from its job in its own clause. The question word quis, quid differs only in those two forms.",
    rows: NO_VOC,
    singular: rows("quī quae quod | quem quam quod | cuius | cui | quō quā quō"),
    plural: rows("quī quae quae | quōs quās quae | quōrum quārum quōrum | quibus | quibus"),
  },
];

/** The personal pronouns: nominative, accusative, genitive, dative, ablative. */
export const PERSONAL: { title: string; meaning: string; singular: string[]; plural: string[] }[] = [
  { title: "ego, nōs", meaning: "I, we", singular: "ego mē meī mihi mē".split(" "), plural: "nōs nōs nostrī/nostrum nōbīs nōbīs".split(" ") },
  { title: "tū, vōs", meaning: "you", singular: "tū tē tuī tibi tē".split(" "), plural: "vōs vōs vestrī/vestrum vōbīs vōbīs".split(" ") },
  { title: "sē", meaning: "himself, herself, themselves", singular: "– sē suī sibi sē".split(" "), plural: "– sē suī sibi sē".split(" ") },
];
export const PERSONAL_CASES = NO_VOC;

export interface Tense {
  name: string;
  /** What the first form means, as a guide to the tense. */
  sense: string;
  forms: string[];
}

export interface VerbTable {
  id: string;
  title: string;
  meaning: string;
  /** The four forms a dictionary gives. */
  parts: string;
  note: string;
  groups: { title: string; tenses: Tense[] }[];
  /** Forms that do not change for person: infinitives, participles, imperatives. */
  others: { name: string; form: string; sense: string }[];
}

const on = (stem: string, endings: string) => endings.split(" ").map((e) => stem + e);

const PERFECT = "ī istī it imus istis ērunt";
const PLUPERFECT = "eram erās erat erāmus erātis erant";
const FUTURE_PERFECT = "erō eris erit erimus eritis erint";
const PERFECT_SUBJ = "erim erīs erit erīmus erītis erint";
const PLUPERFECT_SUBJ = "issem issēs isset issēmus issētis issent";

interface Conjugation {
  id: string;
  title: string;
  meaning: string;
  parts: string;
  note: string;
  stem: string;
  perfect: string;
  participle: string;
  english: [string, string];
  present: string;
  imperfect: string;
  future: string;
  subjunctive: string;
  imperfectSubj: string;
  passive: string;
  passiveImperfect: string;
  passiveFuture: string;
  infinitive: string;
  passiveInfinitive: string;
  presentParticiple: string;
  imperative: string;
}

/** `english` is the plain verb and its past participle: "love", "loved". */
function conjugate(c: Conjugation): VerbTable {
  const [verb, done] = c.english;
  const past = done;
  return {
    id: c.id,
    title: c.title,
    meaning: `to ${verb}`,
    parts: c.parts,
    note: c.note,
    groups: [
      {
        title: "Indicative active",
        tenses: [
          { name: "Present", sense: `I ${verb}, am ${verb.replace(/e$/, "")}ing`, forms: on(c.stem, c.present) },
          { name: "Imperfect", sense: `I was ${verb.replace(/e$/, "")}ing, used to ${verb}`, forms: on(c.stem, c.imperfect) },
          { name: "Future", sense: `I shall ${verb}`, forms: on(c.stem, c.future) },
          { name: "Perfect", sense: `I ${past}, have ${done}`, forms: on(c.perfect, PERFECT) },
          { name: "Pluperfect", sense: `I had ${done}`, forms: on(c.perfect, PLUPERFECT) },
          { name: "Future perfect", sense: `I shall have ${done}`, forms: on(c.perfect, FUTURE_PERFECT) },
        ],
      },
      {
        title: "Subjunctive active",
        tenses: [
          { name: "Present", sense: `that I may ${verb}`, forms: on(c.stem, c.subjunctive) },
          { name: "Imperfect", sense: `that I might ${verb}`, forms: on(c.stem, c.imperfectSubj) },
          { name: "Perfect", sense: `(whether) I have ${done}`, forms: on(c.perfect, PERFECT_SUBJ) },
          { name: "Pluperfect", sense: `(if) I had ${done}`, forms: on(c.perfect, PLUPERFECT_SUBJ) },
        ],
      },
      {
        title: "Indicative passive",
        tenses: [
          { name: "Present", sense: `I am ${done}`, forms: on(c.stem, c.passive) },
          { name: "Imperfect", sense: `I was being ${done}`, forms: on(c.stem, c.passiveImperfect) },
          { name: "Future", sense: `I shall be ${done}`, forms: on(c.stem, c.passiveFuture) },
          { name: "Perfect", sense: `I was ${done}, have been ${done}`, forms: ["sum", "es", "est"].map((f) => `${c.participle} ${f}`).concat(["sumus", "estis", "sunt"].map((f) => `${c.participle.replace(/us$/, "ī")} ${f}`)) },
        ],
      },
    ],
    others: [
      { name: "Infinitive", form: c.infinitive, sense: `to ${verb}` },
      { name: "Passive infinitive", form: c.passiveInfinitive, sense: `to be ${done}` },
      { name: "Perfect infinitive", form: `${c.perfect}isse`, sense: `to have ${done}` },
      { name: "Present participle", form: c.presentParticiple, sense: `${verb.replace(/e$/, "")}ing` },
      { name: "Perfect participle", form: `${c.participle}, -a, -um`, sense: `${done}, having been ${done}` },
      { name: "Future participle", form: `${c.participle.replace(/us$/, "ūrus")}, -a, -um`, sense: `about to ${verb}` },
      { name: "Gerundive", form: `${c.presentParticiple.split(",")[0].replace(/ns$/, "ndus").replace(/ā(?=ndus)/, "a").replace(/ē(?=ndus)/, "e")}, -a, -um`, sense: `to be ${done}` },
      { name: "Imperative", form: c.imperative, sense: `${verb}! (to one, to several)` },
    ],
  };
}

const SUM: VerbTable = {
  id: "sum",
  title: "sum",
  meaning: "to be",
  parts: "sum, esse, fuī",
  note: "Irregular, and the commonest verb in the text. With a perfect participle it makes the perfect passive (missus est, he was sent). Possum (I can) is pot- or pos- in front of these same forms.",
  groups: [
    {
      title: "Indicative",
      tenses: [
        { name: "Present", sense: "I am", forms: "sum es est sumus estis sunt".split(" ") },
        { name: "Imperfect", sense: "I was", forms: "eram erās erat erāmus erātis erant".split(" ") },
        { name: "Future", sense: "I shall be", forms: "erō eris erit erimus eritis erunt".split(" ") },
        { name: "Perfect", sense: "I was, have been", forms: on("fu", PERFECT) },
        { name: "Pluperfect", sense: "I had been", forms: on("fu", PLUPERFECT) },
        { name: "Future perfect", sense: "I shall have been", forms: on("fu", FUTURE_PERFECT) },
      ],
    },
    {
      title: "Subjunctive",
      tenses: [
        { name: "Present", sense: "that I may be", forms: "sim sīs sit sīmus sītis sint".split(" ") },
        { name: "Imperfect", sense: "that I might be", forms: "essem essēs esset essēmus essētis essent".split(" ") },
        { name: "Perfect", sense: "(whether) I have been", forms: on("fu", PERFECT_SUBJ) },
        { name: "Pluperfect", sense: "(if) I had been", forms: on("fu", PLUPERFECT_SUBJ) },
      ],
    },
  ],
  others: [
    { name: "Infinitive", form: "esse", sense: "to be" },
    { name: "Perfect infinitive", form: "fuisse", sense: "to have been" },
    { name: "Future infinitive", form: "futūrum esse, fore", sense: "to be going to be" },
    { name: "Future participle", form: "futūrus, -a, -um", sense: "about to be" },
    { name: "Imperative", form: "es, este", sense: "be! (to one, to several)" },
  ],
};

export const VERBS: VerbTable[] = [
  SUM,
  conjugate({
    id: "first",
    title: "First conjugation: amō",
    meaning: "",
    parts: "amō, amāre, amāvī, amātum",
    note: "The -ā- verbs. The future is in -bō, -bis, -bit; the present subjunctive swaps the ā for an e (amet).",
    stem: "am",
    perfect: "amāv",
    participle: "amātus",
    english: ["love", "loved"],
    present: "ō ās at āmus ātis ant",
    imperfect: "ābam ābās ābat ābāmus ābātis ābant",
    future: "ābō ābis ābit ābimus ābitis ābunt",
    subjunctive: "em ēs et ēmus ētis ent",
    imperfectSubj: "ārem ārēs āret ārēmus ārētis ārent",
    passive: "or āris ātur āmur āminī antur",
    passiveImperfect: "ābar ābāris ābātur ābāmur ābāminī ābantur",
    passiveFuture: "ābor āberis ābitur ābimur ābiminī ābuntur",
    infinitive: "amāre",
    passiveInfinitive: "amārī",
    presentParticiple: "amāns, amantis",
    imperative: "amā, amāte",
  }),
  conjugate({
    id: "second",
    title: "Second conjugation: moneō",
    meaning: "",
    parts: "moneō, monēre, monuī, monitum",
    note: "The -ē- verbs. Future in -bō like the first; the present subjunctive is -eam, -eās.",
    stem: "mon",
    perfect: "monu",
    participle: "monitus",
    english: ["warn", "warned"],
    present: "eō ēs et ēmus ētis ent",
    imperfect: "ēbam ēbās ēbat ēbāmus ēbātis ēbant",
    future: "ēbō ēbis ēbit ēbimus ēbitis ēbunt",
    subjunctive: "eam eās eat eāmus eātis eant",
    imperfectSubj: "ērem ērēs ēret ērēmus ērētis ērent",
    passive: "eor ēris ētur ēmur ēminī entur",
    passiveImperfect: "ēbar ēbāris ēbātur ēbāmur ēbāminī ēbantur",
    passiveFuture: "ēbor ēberis ēbitur ēbimur ēbiminī ēbuntur",
    infinitive: "monēre",
    passiveInfinitive: "monērī",
    presentParticiple: "monēns, monentis",
    imperative: "monē, monēte",
  }),
  conjugate({
    id: "third",
    title: "Third conjugation: mittō",
    meaning: "",
    parts: "mittō, mittere, mīsī, missum",
    note: "The future has no -b-: mittam, mittēs, mittet. That makes mittet (he will send) and mittit (he sends) one letter apart, and the future mittam the same as the present subjunctive.",
    stem: "mitt",
    perfect: "mīs",
    participle: "missus",
    english: ["send", "sent"],
    present: "ō is it imus itis unt",
    imperfect: "ēbam ēbās ēbat ēbāmus ēbātis ēbant",
    future: "am ēs et ēmus ētis ent",
    subjunctive: "am ās at āmus ātis ant",
    imperfectSubj: "erem erēs eret erēmus erētis erent",
    passive: "or eris itur imur iminī untur",
    passiveImperfect: "ēbar ēbāris ēbātur ēbāmur ēbāminī ēbantur",
    passiveFuture: "ar ēris ētur ēmur ēminī entur",
    infinitive: "mittere",
    passiveInfinitive: "mittī",
    presentParticiple: "mittēns, mittentis",
    imperative: "mitte, mittite",
  }),
  conjugate({
    id: "fourth",
    title: "Fourth conjugation: audiō",
    meaning: "",
    parts: "audiō, audīre, audīvī, audītum",
    note: "The -ī- verbs. Future without -b-, like the third: audiam, audiēs. Verbs like capiō and faciō mix the third and fourth: capiō, capis, capiunt, capiam.",
    stem: "aud",
    perfect: "audīv",
    participle: "audītus",
    english: ["hear", "heard"],
    present: "iō īs it īmus ītis iunt",
    imperfect: "iēbam iēbās iēbat iēbāmus iēbātis iēbant",
    future: "iam iēs iet iēmus iētis ient",
    subjunctive: "iam iās iat iāmus iātis iant",
    imperfectSubj: "īrem īrēs īret īrēmus īrētis īrent",
    passive: "ior īris ītur īmur īminī iuntur",
    passiveImperfect: "iēbar iēbāris iēbātur iēbāmur iēbāminī iēbantur",
    passiveFuture: "iar iēris iētur iēmur iēminī ientur",
    infinitive: "audīre",
    passiveInfinitive: "audīrī",
    presentParticiple: "audiēns, audientis",
    imperative: "audī, audīte",
  }),
];
