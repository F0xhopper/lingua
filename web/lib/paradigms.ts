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

/** A verb given form by form, for those that follow no pattern. `t` is "name|sense|six forms". */
function irregular(id: string, title: string, meaning: string, parts: string, note: string, indicative: string[], subjunctive: string[], others: string[]): VerbTable {
  const tense = (t: string): Tense => {
    const [name, sense, forms] = t.split("|");
    return { name, sense, forms: forms.split(" ") };
  };
  return {
    id,
    title,
    meaning,
    parts,
    note,
    groups: [
      { title: "Indicative", tenses: indicative.map(tense) },
      { title: "Subjunctive", tenses: subjunctive.map(tense) },
    ],
    others: others.map((o) => {
      const [name, form, sense] = o.split("|");
      return { name, form, sense };
    }),
  };
}

const CAPIO = conjugate({
  id: "mixed",
  title: "Mixed conjugation: capiō",
  meaning: "",
  parts: "capiō, capere, cēpī, captum",
  note: "Third-conjugation verbs in -iō keep the i wherever the fourth has two vowels together (capiunt, capiam, capiēbam) and drop it elsewhere (capis, capere). Faciō, accipiō, iaciō and fugiō go this way.",
  stem: "cap",
  perfect: "cēp",
  participle: "captus",
  english: ["take", "taken"],
  present: "iō is it imus itis iunt",
  imperfect: "iēbam iēbās iēbat iēbāmus iēbātis iēbant",
  future: "iam iēs iet iēmus iētis ient",
  subjunctive: "iam iās iat iāmus iātis iant",
  imperfectSubj: "erem erēs eret erēmus erētis erent",
  passive: "ior eris itur imur iminī iuntur",
  passiveImperfect: "iēbar iēbāris iēbātur iēbāmur iēbāminī iēbantur",
  passiveFuture: "iar iēris iētur iēmur iēminī ientur",
  infinitive: "capere",
  passiveInfinitive: "capī",
  presentParticiple: "capiēns, capientis",
  imperative: "cape, capite",
});
// "I took" is the simple past; "taken" the participle.
CAPIO.groups[0].tenses[3].sense = "I took, have taken";

const IRREGULAR: VerbTable[] = [
  irregular(
    "deponent",
    "Deponent: loquor",
    "to speak",
    "loquor, loquī, locūtus sum",
    "Passive in form, active in meaning: loquitur is 'he speaks', locūtus est 'he spoke'. There is no active form. Common ones: sequor (follow), morior (die), ingredior (enter), patior (suffer), and in the first conjugation mīror, precor.",
    [
      "Present|I speak|loquor loqueris loquitur loquimur loquiminī loquuntur",
      "Imperfect|I was speaking|loquēbar loquēbāris loquēbātur loquēbāmur loquēbāminī loquēbantur",
      "Future|I shall speak|loquar loquēris loquētur loquēmur loquēminī loquentur",
      "Perfect|I spoke, have spoken|locūtus·sum locūtus·es locūtus·est locūtī·sumus locūtī·estis locūtī·sunt",
    ],
    ["Present|that I may speak|loquar loquāris loquātur loquāmur loquāminī loquantur", "Imperfect|that I might speak|loquerer loquerēris loquerētur loquerēmur loquerēminī loquerentur"],
    ["Infinitive|loquī|to speak", "Perfect infinitive|locūtum esse|to have spoken", "Present participle|loquēns, loquentis|speaking", "Perfect participle|locūtus, -a, -um|having spoken (active in sense)", "Imperative|loquere, loquiminī|speak! (to one, to several)"],
  ),
  irregular(
    "possum",
    "possum",
    "to be able, can",
    "possum, posse, potuī",
    "Pot- in front of the forms of sum, becoming pos- before an s. Followed by an infinitive: potest venīre, he can come.",
    [
      "Present|I can|possum potes potest possumus potestis possunt",
      "Imperfect|I could, was able|poteram poterās poterat poterāmus poterātis poterant",
      "Future|I shall be able|poterō poteris poterit poterimus poteritis poterunt",
      "Perfect|I could, have been able|potuī potuistī potuit potuimus potuistis potuērunt",
    ],
    ["Present|that I may be able|possim possīs possit possīmus possītis possint", "Imperfect|that I might be able|possem possēs posset possēmus possētis possent"],
    ["Infinitive|posse|to be able", "Perfect infinitive|potuisse|to have been able"],
  ),
  irregular(
    "eo",
    "eō",
    "to go",
    "eō, īre, iī (īvī), itum",
    "Very common in compounds: exeō (go out), introeō (go in), trānseō (cross), redeō (return), abeō (go away), pereō (perish). The stem is i-, or e- before a, o and u.",
    [
      "Present|I go|eō īs it īmus ītis eunt",
      "Imperfect|I was going|ībam ībās ībat ībāmus ībātis ībant",
      "Future|I shall go|ībō ībis ībit ībimus ībitis ībunt",
      "Perfect|I went, have gone|iī īstī iit iimus īstis iērunt",
    ],
    ["Present|that I may go|eam eās eat eāmus eātis eant", "Imperfect|that I might go|īrem īrēs īret īrēmus īrētis īrent"],
    ["Infinitive|īre|to go", "Perfect infinitive|īsse|to have gone", "Present participle|iēns, euntis|going", "Imperative|ī, īte|go! (to one, to several)"],
  ),
  irregular(
    "volo",
    "volō",
    "to wish, want, be willing",
    "volō, velle, voluī",
    "Followed by an infinitive: vīs sānus fierī? do you want to be made well? Its present subjunctive is in -im, like sim.",
    [
      "Present|I want|volō vīs vult volumus vultis volunt",
      "Imperfect|I wanted, was wanting|volēbam volēbās volēbat volēbāmus volēbātis volēbant",
      "Future|I shall want|volam volēs volet volēmus volētis volent",
      "Perfect|I wanted, have wanted|voluī voluistī voluit voluimus voluistis voluērunt",
    ],
    ["Present|that I may want|velim velīs velit velīmus velītis velint", "Imperfect|that I might want|vellem vellēs vellet vellēmus vellētis vellent"],
    ["Infinitive|velle|to want", "Perfect infinitive|voluisse|to have wanted", "Present participle|volēns, volentis|wanting, willing"],
  ),
  irregular(
    "nolo",
    "nōlō",
    "to be unwilling, not to want",
    "nōlō, nōlle, nōluī",
    "Volō with nōn in front. Its imperative with an infinitive is how Latin says 'do not': nōlī timēre, do not be afraid; nōlīte iūdicāre, do not judge.",
    [
      "Present|I do not want|nōlō nōn·vīs nōn·vult nōlumus nōn·vultis nōlunt",
      "Imperfect|I did not want|nōlēbam nōlēbās nōlēbat nōlēbāmus nōlēbātis nōlēbant",
      "Future|I shall not want|nōlam nōlēs nōlet nōlēmus nōlētis nōlent",
      "Perfect|I did not want, refused|nōluī nōluistī nōluit nōluimus nōluistis nōluērunt",
    ],
    ["Present|that I may not want|nōlim nōlīs nōlit nōlīmus nōlītis nōlint", "Imperfect|that I might not want|nōllem nōllēs nōllet nōllēmus nōllētis nōllent"],
    ["Infinitive|nōlle|to be unwilling", "Imperative|nōlī, nōlīte|do not … (with an infinitive)"],
  ),
  irregular(
    "fero",
    "ferō",
    "to carry, bring, bear",
    "ferō, ferre, tulī, lātum",
    "Third conjugation with some vowels dropped (fers, fert, ferre), and stems from other verbs altogether in the perfect (tulī) and participle (lātus). Compounds: afferō (bring to), offerō (offer), auferō (take away), referō (bring back).",
    [
      "Present|I carry|ferō fers fert ferimus fertis ferunt",
      "Imperfect|I was carrying|ferēbam ferēbās ferēbat ferēbāmus ferēbātis ferēbant",
      "Future|I shall carry|feram ferēs feret ferēmus ferētis ferent",
      "Perfect|I carried, have carried|tulī tulistī tulit tulimus tulistis tulērunt",
    ],
    ["Present|that I may carry|feram ferās ferat ferāmus ferātis ferant", "Imperfect|that I might carry|ferrem ferrēs ferret ferrēmus ferrētis ferrent"],
    ["Infinitive|ferre|to carry", "Passive infinitive|ferrī|to be carried", "Perfect infinitive|tulisse|to have carried", "Present participle|ferēns, ferentis|carrying", "Perfect participle|lātus, -a, -um|carried", "Imperative|fer, ferte|carry! (to one, to several)"],
  ),
  irregular(
    "fio",
    "fīō",
    "to become, be made, happen",
    "fīō, fierī, factus sum",
    "Serves as the passive of faciō: factum est, it was made, it came to pass. Active in form in the present, passive in the perfect.",
    [
      "Present|I become, am made|fīō fīs fit fīmus fītis fīunt",
      "Imperfect|I was becoming|fīēbam fīēbās fīēbat fīēbāmus fīēbātis fīēbant",
      "Future|I shall become|fīam fīēs fīet fīēmus fīētis fīent",
      "Perfect|I became, was made|factus·sum factus·es factus·est factī·sumus factī·estis factī·sunt",
    ],
    ["Present|that I may become|fīam fīās fīat fīāmus fīātis fīant", "Imperfect|that I might become|fierem fierēs fieret fierēmus fierētis fierent"],
    ["Infinitive|fierī|to become, be made", "Perfect infinitive|factum esse|to have become", "Perfect participle|factus, -a, -um|made, having become"],
  ),
];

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
  CAPIO,
  ...IRREGULAR,
];
// The third and fourth conjugations come before the mixed one, which borrows from both.

/** A plain list: a Latin word or phrase, what it means, and sometimes a note or an example. */
export interface Entry {
  latin: string;
  english: string;
  note?: string;
}
export interface WordList {
  title: string;
  note?: string;
  entries: Entry[];
}

const list = (title: string, note: string | undefined, entries: string[]): WordList => ({
  title,
  note,
  entries: entries.map((e) => {
    const [latin, english, extra] = e.split("|");
    return { latin, english, note: extra };
  }),
});

/** What each case is for. */
export const CASE_USES: WordList[] = [
  list("Nominative", "The subject, and whatever is said to be the same as it.", ["Deus cāritās est|God is love|subject, and complement after sum", "vēnit Iēsūs|Jesus came|the subject often follows the verb"]),
  list("Vocative", "The person spoken to. Like the nominative except in second-declension -us nouns.", ["Domine, salvā nōs|Lord, save us|-us becomes -e", "fīlī, dīmittuntur tibi peccāta|son, your sins are forgiven|-ius becomes -ī"]),
  list("Accusative", "The direct object, and the goal of motion.", [
    "vīdit hominem|he saw a man|direct object",
    "vēnit in cīvitātem|he came into the city|after prepositions of motion",
    "mānsit ibi duōs diēs|he stayed there two days|how long",
    "dīcunt eum venīre|they say that he is coming|subject of an infinitive in reported speech",
  ]),
  list("Genitive", "Usually 'of': one noun depending on another.", ["fīlius Deī|the son of God|possession, relation", "ūnus discipulōrum|one of the disciples|part of a whole", "plēnus grātiae|full of grace|with some adjectives", "memor verbī|mindful of the word|with verbs of remembering and forgetting"]),
  list("Dative", "'To' or 'for' a person: the one affected.", [
    "dīxit eīs|he said to them|indirect object",
    "crēdite mihi|believe me|the only object of some verbs: crēdō, serviō, placeō, noceō",
    "nōmen eī erat Iōhannēs|his name was John|possession, with sum",
    "bonum est nōbīs hīc esse|it is good for us to be here|the person concerned",
  ]),
  list("Ablative", "'By, with, from, in'. With a preposition, read the preposition; alone, look for one of these.", [
    "verbō sānāvit|he healed with a word|means or instrument",
    "ā Deō missus|sent by God|the agent, with ā or ab",
    "tertiā diē|on the third day|time when",
    "magnā vōce|with a loud voice|manner",
    "maior Iōhanne|greater than John|comparison, without quam",
    "hīs dictīs, abiit|when this had been said, he went away|ablative absolute",
  ]),
];

/** Nouns that do not go quite like the tables. */
export const ODD_NOUNS = list("Worth knowing", "Common nouns that step outside their pattern.", [
  "Iēsūs|Jesus|accusative Iēsum; every other case Iēsū",
  "deus|God, a god|vocative Deus; plural diī or deī, dative and ablative dīs or deīs",
  "fīlius|son|vocative fīlī; so with other nouns in -ius",
  "domus, f.|house|fourth declension with second-declension forms mixed in: domō (from home), domum (homewards), domī (at home)",
  "vir, virī|man|second declension without -us; so puer, ager, magister",
  "homō, hominis|man, human being|third declension; the stem is homin-",
  "caro, carnis, f.|flesh|third declension; the stem is carn-",
  "iter, itineris, n.|journey, way|third declension; the stem is itiner-",
  "vīs, f.|force, power|accusative vim, ablative vī; plural vīrēs, strength",
  "locus|place|plural loca, neuter",
]);

/** Comparison of adjectives and the adverbs made from them. */
export const COMPARISON: { title: string; note: string; head: string[]; rows: string[][] }[] = [
  {
    title: "Comparison",
    note: "The comparative (-ior, neuter -ius) declines like a third-declension noun: maior, maiōris. 'Than' is quam, or a plain ablative. The superlative goes like bonus.",
    head: ["", "Positive", "Comparative", "Superlative"],
    rows: [
      ["high", "altus", "altior, altius", "altissimus"],
      ["strong", "fortis", "fortior, fortius", "fortissimus"],
      ["wretched", "miser", "miserior", "miserrimus"],
      ["easy", "facilis", "facilior", "facillimus"],
      ["good", "bonus", "melior, melius", "optimus"],
      ["bad", "malus", "peior, peius", "pessimus"],
      ["great", "magnus", "maior, maius", "maximus"],
      ["small", "parvus", "minor, minus", "minimus"],
      ["much, many", "multus", "plūs (plūrēs)", "plūrimus"],
    ],
  },
  {
    title: "Adverbs",
    note: "From bonus-type adjectives the adverb ends in -ē; from third-declension ones in -iter. The comparative adverb is the neuter comparative (-ius); the superlative ends in -issimē.",
    head: ["", "Adverb", "Comparative", "Superlative"],
    rows: [
      ["justly", "iūstē", "iūstius", "iūstissimē"],
      ["bravely", "fortiter", "fortius", "fortissimē"],
      ["well", "bene", "melius", "optimē"],
      ["badly", "male", "peius", "pessimē"],
      ["greatly", "magnopere", "magis", "maximē"],
      ["much", "multum", "plūs", "plūrimum"],
      ["little", "paulum", "minus", "minimē"],
    ],
  },
];

/** More pronouns, as lists: the ones that need only a line each. */
export const MORE_PRONOUNS = list("Others", "Declined like the tables above unless noted.", [
  "quis? quid?|who? what?|as quī, except these two forms; after sī, nisi, nē it means 'anyone, anything'",
  "īdem, eadem, idem|the same|is, ea, id with -dem added: eiusdem, eundem",
  "iste, ista, istud|that (of yours)|like ille",
  "aliquis, aliquid|someone, something|like quis",
  "quīdam, quaedam, quoddam|a certain|quī with -dam added",
  "quīcumque, quaecumque, quodcumque|whoever, whatever|quī with -cumque added",
  "nēmō|no one|accusative nēminem, dative nēminī",
  "nihil|nothing|does not change",
  "alius, alia, aliud|another, other|genitive alterīus, dative aliī",
  "tōtus, sōlus, ūllus, nūllus|whole, alone, any, none|like bonus, but genitive in -īus and dative in -ī",
  "meus, tuus, suus|my, your, his/her/their own|like bonus; the vocative of meus is mī",
  "noster, vester|our, your (pl.)|like bonus, without the e: nostrī, vestrum",
]);

export const NUMBERS: { n: string; roman: string; cardinal: string; ordinal: string }[] = [
  ["1", "I", "ūnus, ūna, ūnum", "prīmus"],
  ["2", "II", "duo, duae, duo", "secundus"],
  ["3", "III", "trēs, tria", "tertius"],
  ["4", "IV", "quattuor", "quārtus"],
  ["5", "V", "quīnque", "quīntus"],
  ["6", "VI", "sex", "sextus"],
  ["7", "VII", "septem", "septimus"],
  ["8", "VIII", "octō", "octāvus"],
  ["9", "IX", "novem", "nōnus"],
  ["10", "X", "decem", "decimus"],
  ["11", "XI", "ūndecim", "ūndecimus"],
  ["12", "XII", "duodecim", "duodecimus"],
  ["20", "XX", "vīgintī", "vīcēsimus"],
  ["30", "XXX", "trīgintā", "trīcēsimus"],
  ["40", "XL", "quadrāgintā", "quadrāgēsimus"],
  ["50", "L", "quīnquāgintā", "quīnquāgēsimus"],
  ["70", "LXX", "septuāgintā", "septuāgēsimus"],
  ["100", "C", "centum", "centēsimus"],
  ["1000", "M", "mīlle; plural mīlia", "mīllēsimus"],
].map(([n, roman, cardinal, ordinal]) => ({ n, roman, cardinal, ordinal }));

export const NUMBER_NOTES = list("How they decline", "From four to a hundred the numbers do not change. Ordinals go like bonus.", [
  "ūnus|one|like bonus, but genitive ūnīus and dative ūnī",
  "duo|two|duōs, duās; duōrum, duārum; duōbus, duābus",
  "trēs|three|neuter tria; genitive trium; dative and ablative tribus",
  "mīlia|thousands|a neuter plural noun with a genitive: quīnque mīlia hominum, five thousand men",
  "semel, bis, ter|once, twice, three times|then quater, quīnquiēs, and septiēs for seven times",
]);

export const PREPOSITIONS: WordList[] = [
  list("With the accusative", "Mostly motion towards, or position relative to something.", [
    "ad|to, towards, at|vēnit ad eum, he came to him",
    "adversus|against, towards",
    "ante|before, in front of",
    "apud|with, among, at the house of|apud vōs, among you",
    "circā, circum|around, about",
    "contrā|against, opposite",
    "extrā|outside",
    "inter|between, among",
    "intrā|within",
    "iuxtā|beside, near",
    "ob|on account of",
    "per|through, by means of|per ipsum, through him",
    "post|after, behind",
    "prope|near",
    "propter|because of|propter nōmen meum, for my name's sake",
    "secundum|according to|secundum Scrīptūrās",
    "suprā|above",
    "trāns|across",
    "ultrā|beyond",
    "ūsque ad|as far as, until",
  ]),
  list("With the ablative", "Mostly where from, or with whom.", [
    "ā, ab|from; by (a person)|ā before a consonant, ab before a vowel",
    "cōram|in the presence of",
    "cum|with|joined on after a pronoun: mēcum, vōbīscum",
    "dē|down from; about, concerning",
    "ē, ex|out of, from|ex before a vowel",
    "prae|before; because of|prae gaudiō, for joy",
    "prō|for, on behalf of; in front of",
    "sine|without",
  ]),
  list("With either", "Accusative for motion to a place, ablative for rest in it.", [
    "in + accusative|into, to, against|intrāvit in domum, he went into the house",
    "in + ablative|in, on, among|erat in domō, he was in the house",
    "sub + accusative|to beneath, up to",
    "sub + ablative|under|sub lēge, under the law",
    "super + accusative|over, upon, above|super aquās, upon the waters",
    "super + ablative|about, concerning",
  ]),
];

export const LITTLE_WORDS: WordList[] = [
  list("Joining", "Autem, enim, vērō and -que never come first in their clause; translate them first all the same.", [
    "et|and; also, even|et … et, both … and",
    "-que|and|attached to the second word: sacerdōtēs scrībaeque",
    "atque, ac|and, and also",
    "sed|but",
    "autem|but, and, now|second word; often just marks a new step in the story",
    "vērō|but, indeed|second word",
    "enim|for|second word",
    "nam|for",
    "ergō, igitur, itaque|therefore, so, then",
    "aut, vel|or|aut … aut, either … or",
    "neque, nec|and not, nor|neque … neque, neither … nor",
    "etiam, quoque|also, even|quoque follows its word",
    "tamen|yet, nevertheless",
  ]),
  list("Opening a clause", "The mood of the verb often decides which meaning is meant.", [
    "ut + subjunctive|in order to, so that; that|purpose, result, or the thing asked",
    "ut + indicative|as, when",
    "nē + subjunctive|so that … not, lest; that … not",
    "quia, quoniam, quod|because; that|after verbs of saying and knowing, simply 'that'",
    "sī|if",
    "nisi|unless, if not; except",
    "cum + subjunctive|when, since, although",
    "cum + indicative|when|as a preposition: with",
    "dum|while; until",
    "dōnec|until",
    "postquam|after",
    "antequam, priusquam|before",
    "sīcut|just as, like",
    "quasi, tamquam|as if, like",
    "quam|than; how; as|after a comparative, than",
    "ubi|where; when",
    "unde|from where",
    "quō|to where",
  ]),
  list("Asking", "A question needs no change of word order.", [
    "-ne|(marks a question)|attached to the first word: vidēsne? do you see?",
    "nōnne|surely …?|expects the answer yes",
    "num, numquid|surely not …?|expects the answer no",
    "quis? quid?|who? what?",
    "cūr? quārē?|why?",
    "quōmodo?|how?",
    "ubi? unde? quō?|where? from where? to where?",
    "quandō?|when?",
    "quot? quantus?|how many? how great?",
  ]),
  list("Time, place and manner", undefined, [
    "nunc, iam|now; already|nōn iam, no longer",
    "tunc|then",
    "adhūc|still, as yet",
    "statim, continuō|at once, immediately",
    "iterum, rūrsus|again",
    "semper|always",
    "numquam|never",
    "hodiē, crās, herī|today, tomorrow, yesterday",
    "hīc, ibi, illīc|here, there",
    "hūc, illūc|to here, to there",
    "ita, sīc|thus, so",
    "valdē, nimis|very, exceedingly",
    "nōn, haud|not",
    "ecce|behold, look",
    "āmēn|truly; so be it",
  ]),
];
