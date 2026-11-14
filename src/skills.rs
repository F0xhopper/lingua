//! The skill taxonomy and the rules that detect each skill in a parsed sentence.

/// One token of a parsed sentence, as needed by the detection rules.
#[derive(Debug, Clone, Default)]
pub struct ParseTok {
    pub lemma: String,
    /// PROIEL part-of-speech tag, e.g. `V-`, `Nb`, `G-`.
    pub pos: String,
    /// PROIEL 10-character morphology string.
    pub morph: String,
    /// Index of the head token in the same slice.
    pub head: Option<usize>,
    pub relation: String,
    /// Empty tokens (elided verbs etc.) have no form.
    pub empty: bool,
}

impl ParseTok {
    fn m(&self, i: usize) -> char {
        self.morph.chars().nth(i).unwrap_or('-')
    }
    pub fn tense(&self) -> char {
        self.m(2)
    }
    pub fn mood(&self) -> char {
        self.m(3)
    }
    pub fn voice(&self) -> char {
        self.m(4)
    }
    pub fn case(&self) -> char {
        self.m(6)
    }
    pub fn degree(&self) -> char {
        self.m(7)
    }
    pub fn is_verb(&self) -> bool {
        self.pos == "V-"
    }
    pub fn is_deponent(&self) -> bool {
        self.is_verb() && self.lemma.ends_with("or")
    }
}

pub struct Skill {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    /// Contribution to sentence difficulty.
    pub weight: f32,
    /// False for skills met in nearly every sentence: they are tracked through
    /// probes only and are not offered as drills.
    pub tagged: bool,
    /// Short explainer shown before a drill.
    pub card: &'static str,
}

pub const SKILLS: &[Skill] = &[
    Skill { id: "case.nomacc", name: "Subject and object", group: "Cases", weight: 0.0, tagged: false,
        card: "The nominative marks the subject; the accusative marks the direct object and follows many prepositions (ad, in + motion, per)." },
    Skill { id: "case.gen", name: "Genitive", group: "Cases", weight: 0.5, tagged: true,
        card: "The genitive usually means 'of': possession (filius Dei, the son of God), or a part of a whole (unus discipulorum, one of the disciples)." },
    Skill { id: "case.dat", name: "Dative", group: "Cases", weight: 1.0, tagged: true,
        card: "The dative is the 'to/for' case: the indirect object (dixit eis, he said to them). Some verbs take it as their only object (credo, servio, placeo)." },
    Skill { id: "case.abl", name: "Ablative", group: "Cases", weight: 1.0, tagged: true,
        card: "The ablative covers 'by, with, from, in'. With a preposition (in, cum, ex, de, ab) read the preposition; alone it is usually means or manner (verbo, by a word)." },
    Skill { id: "case.voc", name: "Vocative", group: "Cases", weight: 0.5, tagged: true,
        card: "The vocative addresses someone directly: Domine (O Lord), fili (son). It differs from the nominative mainly in second-declension -us nouns." },
    Skill { id: "tense.present", name: "Present tense", group: "Tenses", weight: 0.0, tagged: false,
        card: "The present: dicit, he says or he is saying." },
    Skill { id: "tense.imperfect", name: "Imperfect", group: "Tenses", weight: 1.0, tagged: true,
        card: "The imperfect (-bat, -bant; erat) is ongoing or repeated past action: dicebat, he was saying, he used to say. Contrast the perfect dixit, he said." },
    Skill { id: "tense.future", name: "Future", group: "Tenses", weight: 1.5, tagged: true,
        card: "The future: -bit in the first two conjugations (amabit), -et/-ent in the others (dicet, venient). Watch dicet (will say) against dicit (says)." },
    Skill { id: "tense.perfect", name: "Perfect", group: "Tenses", weight: 1.0, tagged: true,
        card: "The perfect is a completed past action: dixit, he said or he has said. It is built on the third principal part (dic- becomes dix-)." },
    Skill { id: "tense.pluperfect", name: "Pluperfect", group: "Tenses", weight: 2.0, tagged: true,
        card: "The pluperfect (-erat, or -isset in the subjunctive) is one step further back: dixerat, he had said." },
    Skill { id: "tense.futperf", name: "Future perfect", group: "Tenses", weight: 2.5, tagged: true,
        card: "The future perfect (-erit, -erint): dixerit, he will have said. Common after si and cum, where English uses a plain present: 'if he says'." },
    Skill { id: "mood.subjunctive", name: "Subjunctive", group: "Verb forms", weight: 2.0, tagged: true,
        card: "The subjunctive marks what is wished, intended or dependent, not stated as fact. On its own: fiat (let it be done). Mostly it is found after ut, ne, cum and in indirect questions." },
    Skill { id: "mood.imperative", name: "Imperative", group: "Verb forms", weight: 1.0, tagged: true,
        card: "Commands: singular dic, veni, ama; plural dicite, venite, amate. Negative commands use noli/nolite + infinitive." },
    Skill { id: "mood.infinitive", name: "Infinitive", group: "Verb forms", weight: 1.0, tagged: true,
        card: "The infinitive (dicere, to say; dixisse, to have said; dici, to be said) completes verbs like possum and volo, or acts as the verb of an indirect statement." },
    Skill { id: "mood.participle", name: "Participle", group: "Verb forms", weight: 2.0, tagged: true,
        card: "Participles are verbal adjectives agreeing with a noun: present dicens (saying), perfect passive dictus (having been said), future dicturus (about to say). The Vulgate uses them constantly: respondens dixit, answering he said." },
    Skill { id: "form.gerund", name: "Gerund", group: "Verb forms", weight: 3.0, tagged: true,
        card: "The gerund is a verbal noun in -nd-: ad docendum (for teaching), docendo (by teaching)." },
    Skill { id: "form.gerundive", name: "Gerundive", group: "Verb forms", weight: 3.0, tagged: true,
        card: "The gerundive is a verbal adjective in -ndus: 'to be done'. With esse it expresses obligation (faciendum est, it must be done); with ad it expresses purpose (ad faciendam voluntatem, to do the will)." },
    Skill { id: "form.supine", name: "Supine", group: "Verb forms", weight: 3.5, tagged: true,
        card: "The supine in -um follows verbs of motion to express purpose: venit salvatum, he came to save." },
    Skill { id: "voice.passive", name: "Passive voice", group: "Verb forms", weight: 1.5, tagged: true,
        card: "Passive endings -r, -ris, -tur, -mur, -mini, -ntur: dicitur, it is said. In the perfect the passive is two words: dictum est, it was said. The agent takes a/ab + ablative (a Deo, by God)." },
    Skill { id: "verb.deponent", name: "Deponent verbs", group: "Verb forms", weight: 2.0, tagged: true,
        card: "Deponent verbs look passive but mean active: loquitur (he speaks), secutus est (he followed), mortuus est (he died)." },
    Skill { id: "syn.perf_passive", name: "Perfect passive (factus est)", group: "Verb forms", weight: 2.0, tagged: true,
        card: "The perfect passive is two words: perfect participle + a form of esse. Missus est = he was sent (not 'he is sent'); missi sunt = they were sent." },
    Skill { id: "adj.comparative", name: "Comparative", group: "Adjectives and pronouns", weight: 1.5, tagged: true,
        card: "Comparatives end in -ior, -ius (maior, greater). 'Than' is quam, or a bare ablative: maior me, greater than I." },
    Skill { id: "adj.superlative", name: "Superlative", group: "Adjectives and pronouns", weight: 1.5, tagged: true,
        card: "Superlatives end in -issimus (or -errimus, -illimus): altissimus, highest or most high." },
    Skill { id: "pron.relative", name: "Relative clauses (qui, quae, quod)", group: "Adjectives and pronouns", weight: 1.5, tagged: true,
        card: "The relative pronoun takes gender and number from the word it refers to, but its case from its job in its own clause: vir quem vidi, the man whom I saw." },
    Skill { id: "pron.demonstrative", name: "Demonstratives (hic, ille, iste)", group: "Adjectives and pronouns", weight: 0.5, tagged: true,
        card: "Hic (this), ille (that), iste (that of yours), idem (the same), and ipse when it points (ex ipsis, of those very ones). With a noun they point: in illa die, on that day. Alone they are pronouns: illi dixerunt, they said." },
    Skill { id: "pron.reflexive", name: "Reflexives (se, suus)", group: "Adjectives and pronouns", weight: 1.0, tagged: true,
        card: "Se and suus refer back to the subject of the clause: dixit discipulis suis, he said to his own disciples. Eius means 'his' of someone else." },
    Skill { id: "pron.interrogative", name: "Question words", group: "Adjectives and pronouns", weight: 1.0, tagged: true,
        card: "Quis (who), quid (what, why), ubi (where), quomodo (how), quare (why), unde (from where). Numquid expects 'no'; nonne expects 'yes'." },
    Skill { id: "syn.abl_absolute", name: "Ablative absolute", group: "Constructions", weight: 3.5, tagged: true,
        card: "A noun and a participle, both in the ablative, standing apart from the main clause and giving its circumstances: his dictis, 'these things having been said' = when he had said this. Translate with when, after, since or while." },
    Skill { id: "syn.aci", name: "Indirect statement (accusative + infinitive)", group: "Constructions", weight: 3.5, tagged: true,
        card: "After verbs of saying, thinking and perceiving, the reported subject goes into the accusative and its verb into the infinitive: dicunt eum venisse, they say that he has come. Supply 'that' in English." },
    Skill { id: "syn.quod_statement", name: "Reported statement with quia / quod / quoniam", group: "Constructions", weight: 1.5, tagged: true,
        card: "The Vulgate often reports speech with quia, quod or quoniam and a finite verb, where classical Latin uses the infinitive: scio quia venit, I know that he is coming. Here these words mean 'that', not 'because'." },
    Skill { id: "syn.ut_purpose", name: "ut + subjunctive: purpose and result", group: "Constructions", weight: 2.5, tagged: true,
        card: "Ut + subjunctive gives a purpose ('in order that, to') or a result ('so that'): venit ut testimonium perhiberet, he came to bear witness. Ut + indicative means 'as' or 'when'." },
    Skill { id: "syn.ut_noun", name: "ut + subjunctive after verbs of asking and commanding", group: "Constructions", weight: 3.0, tagged: true,
        card: "After verbs of asking, commanding or bringing about, ut + subjunctive is the thing asked: rogabat eum ut maneret, he asked him to stay." },
    Skill { id: "syn.ne_clause", name: "ne clauses", group: "Constructions", weight: 3.0, tagged: true,
        card: "Ne + subjunctive is a negative purpose or request: 'lest, so that ... not, not to'. Praecepit eis ne cui dicerent, he ordered them not to tell anyone. On its own with a perfect subjunctive it forbids: ne timueritis, do not be afraid." },
    Skill { id: "syn.cum_clause", name: "cum + subjunctive", group: "Constructions", weight: 2.5, tagged: true,
        card: "Cum as a conjunction with the subjunctive means 'when, since, although': cum venisset, when he had come. Do not confuse it with the preposition cum + ablative, 'with'." },
    Skill { id: "syn.conditional", name: "Conditions (si, nisi)", group: "Constructions", weight: 2.0, tagged: true,
        card: "Si (if) and nisi (unless, if not). Indicative for open conditions; imperfect or pluperfect subjunctive for unreal ones: si scires, if you knew." },
    Skill { id: "syn.temporal", name: "Time clauses (dum, donec, postquam)", group: "Constructions", weight: 1.5, tagged: true,
        card: "Dum (while, until), donec (until), postquam (after), priusquam and antequam (before), cum + indicative (when)." },
    Skill { id: "syn.indirect_question", name: "Indirect questions", group: "Constructions", weight: 3.5, tagged: true,
        card: "A question reported after a verb of asking or knowing puts its verb in the subjunctive: nesciebant quid diceret, they did not know what he was saying. Translate the subjunctive as an ordinary verb." },
];

pub fn skill(id: &str) -> Option<&'static Skill> {
    SKILLS.iter().find(|s| s.id == id)
}

/// Name of a skill known at compile time; falls back to the id.
pub fn skill_name_static(id: &'static str) -> &'static str {
    skill(id).map(|s| s.name).unwrap_or(id)
}

pub fn skill_name(id: &str) -> &str {
    skill(id).map(|s| s.name).unwrap_or(id)
}

const NOMINAL: &[&str] = &["Nb", "Ne", "A-", "Pp", "Pd", "Pr", "Pi", "Px", "Ps", "Pt", "Pk", "Pc", "Ma", "Mo"];

fn children<'a>(toks: &'a [ParseTok], i: usize) -> impl Iterator<Item = &'a ParseTok> {
    toks.iter().filter(move |t| t.head == Some(i))
}

/// Verbs whose perfect is deponent in form though the present is not (ausus est, he dared).
const SEMI_DEPONENT: &[&str] = &["audeo", "gaudeo", "soleo", "fido", "confido", "diffido"];

/// Words that announce a result clause (ita ... ut).
const CORRELATIVES: &[&str] = &["ita", "sic", "tam", "adeo", "tantus", "talis", "tot"];

/// Verbs governed by a conjunction, looking through coordination ("cum esset ... et essent").
fn governed_verbs(toks: &[ParseTok], i: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for (j, c) in toks.iter().enumerate() {
        if c.head != Some(i) {
            continue;
        }
        if c.is_verb() {
            out.push(j);
        } else if c.pos == "C-" {
            out.extend(toks.iter().enumerate().filter(|(_, g)| g.head == Some(j) && g.is_verb()).map(|(k, _)| k));
        }
    }
    out
}

/// The form of sum that makes a two-word verb with participle `i` (missus est, locutus erat).
/// The treebank attaches it either as the participle's head or as a child.
fn sum_with(toks: &[ParseTok], i: usize) -> Option<&ParseTok> {
    toks[i].head.map(|h| &toks[h]).filter(|h| h.lemma == "sum").or_else(|| children(toks, i).find(|c| c.lemma == "sum" && c.is_verb()))
}

/// Subjunctive in one word (esset) or two (baptizatus esset).
fn is_subjunctive(toks: &[ParseTok], i: usize) -> bool {
    let t = &toks[i];
    t.mood() == 's' || (t.mood() == 'p' && sum_with(toks, i).map(|a| a.mood() == 's').unwrap_or(false))
}

/// How a verb's clause attaches to the rest of the sentence. For a two-word verb whose
/// auxiliary is the head, that is the auxiliary's relation.
fn clause_relation(toks: &[ParseTok], i: usize) -> &str {
    match toks[i].head.map(|h| &toks[h]) {
        Some(h) if toks[i].mood() == 'p' && h.lemma == "sum" => &h.relation,
        _ => &toks[i].relation,
    }
}

/// Detect every tagged skill a sentence exercises. `toks` must include empty
/// tokens so that head indices stay valid.
pub fn detect(toks: &[ParseTok]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let mut add = |id: &'static str| {
        if !out.contains(&id) {
            out.push(id)
        }
    };
    for (i, t) in toks.iter().enumerate() {
        if t.empty {
            continue;
        }
        let nominal = NOMINAL.contains(&t.pos.as_str()) || (t.is_verb() && matches!(t.mood(), 'p' | 'g' | 'd'));
        if nominal {
            match t.case() {
                'g' => add("case.gen"),
                'd' => add("case.dat"),
                'b' => add("case.abl"),
                'v' if !t.is_verb() => add("case.voc"),
                _ => {}
            }
        }
        if matches!(t.degree(), 'c') && matches!(t.pos.as_str(), "A-" | "Df") {
            add("adj.comparative");
        }
        if matches!(t.degree(), 's') && matches!(t.pos.as_str(), "A-" | "Df") {
            add("adj.superlative");
        }
        match t.pos.as_str() {
            "Pr" => add("pron.relative"),
            "Pd" => add("pron.demonstrative"),
            "Pk" | "Pt" => add("pron.reflexive"),
            "Pi" | "Du" => {
                add("pron.interrogative");
                // Indirect question: the nearest verb above is subjunctive and its clause is
                // subordinate (a main-clause subjunctive is a direct, deliberative question).
                let mut cur = t.head;
                let mut hops = 0;
                while let Some(h) = cur {
                    let ht = &toks[h];
                    if ht.is_verb() && !ht.empty {
                        let rel = clause_relation(toks, h);
                        if is_subjunctive(toks, h) && rel != "pred" && rel != "parpred" && rel != "voc" {
                            add("syn.indirect_question");
                        }
                        break;
                    }
                    cur = ht.head;
                    hops += 1;
                    if hops > 6 {
                        break;
                    }
                }
            }
            _ => {}
        }
        if t.is_verb() {
            let finite = matches!(t.mood(), 'i' | 's');
            // A form of sum that only helps make a two-word verb (scriptum erat) has no tense of
            // its own to teach: the whole is a pluperfect, tagged below from the participle.
            let helper = t.lemma == "sum" && {
                let part = |p: &ParseTok| p.is_verb() && p.mood() == 'p' && p.tense() == 'r';
                t.head.map(|h| part(&toks[h])).unwrap_or(false) || children(toks, i).any(|c| part(c) && c.relation == "xobj")
            };
            if finite && !helper {
                match t.tense() {
                    'i' => add("tense.imperfect"),
                    'f' => add("tense.future"),
                    'r' => add("tense.perfect"),
                    'l' => add("tense.pluperfect"),
                    't' => add("tense.futperf"),
                    _ => {}
                }
            }
            match t.mood() {
                's' => add("mood.subjunctive"),
                'm' => add("mood.imperative"),
                'n' => add("mood.infinitive"),
                'p' => add("mood.participle"),
                'd' => add("form.gerund"),
                'g' => add("form.gerundive"),
                'u' => add("form.supine"),
                _ => {}
            }
            if t.is_deponent() {
                add("verb.deponent");
            } else if t.voice() == 'p' && t.mood() != 'p' && t.mood() != 'g' {
                add("voice.passive");
            }
            // Ablative absolute: ablative participle used adverbially with its own subject.
            if t.mood() == 'p' && t.case() == 'b' && children(toks, i).any(|c| c.relation == "sub") {
                add("syn.abl_absolute");
            }
            // Accusative and infinitive: infinitive with an accusative subject.
            if t.mood() == 'n' {
                // The subject may sit under a coordinator (sacerdotes ... et omne concilium), and an
                // indeclinable name (Hierusalem) shows no case.
                let acc_subject = |c: &ParseTok| c.relation == "sub" && (c.case() == 'a' || (matches!(c.pos.as_str(), "Ne" | "F-") && c.case() == '-'));
                let direct = children(toks, i).any(acc_subject);
                let coordinated = toks.iter().enumerate().any(|(j, c)| c.head == Some(i) && c.pos == "C-" && children(toks, j).any(acc_subject));
                if direct || coordinated {
                    add("syn.aci");
                }
            }
            // Participle + sum: the perfect passive (missus est) and the perfect of deponents
            // (locutus est) and semi-deponents (ausus est). The tense of sum sets the tense of
            // the whole: est = perfect, erat = pluperfect, erit = future perfect.
            if t.mood() == 'p' && t.tense() == 'r' {
                let active_sense = t.is_deponent() || SEMI_DEPONENT.contains(&t.lemma.as_str());
                if t.voice() == 'p' || active_sense {
                    if let Some(aux) = sum_with(toks, i) {
                        if active_sense {
                            add("verb.deponent");
                        } else {
                            add("syn.perf_passive");
                            add("voice.passive");
                        }
                        if matches!(aux.mood(), 'i' | 's') {
                            match aux.tense() {
                                'p' => add("tense.perfect"),
                                'i' => add("tense.pluperfect"),
                                'f' => add("tense.futperf"),
                                _ => {}
                            }
                            if aux.mood() == 's' {
                                add("mood.subjunctive");
                            }
                        }
                    }
                }
            }
        }
        // Prohibition: ne as an adverb on a subjunctive main verb (ne timueritis, do not fear).
        if t.lemma == "ne" && t.pos != "G-" && t.head.map(|h| toks[h].is_verb() && is_subjunctive(toks, h)).unwrap_or(false) {
            add("syn.ne_clause");
        }
        // The treebank occasionally labels the conjunction cum as a preposition.
        let governed = governed_verbs(toks, i);
        let conjunction = t.pos == "G-" || (t.lemma == "cum" && t.pos == "R-" && !governed.is_empty());
        if conjunction {
            let subj_child = governed.iter().any(|&j| is_subjunctive(toks, j));
            match t.lemma.as_str() {
                "ut" if subj_child => {
                    // "ita ... ut" is a result clause even though the treebank hangs it on ita.
                    let result = t.head.map(|h| CORRELATIVES.contains(&toks[h].lemma.as_str())).unwrap_or(false);
                    if t.relation == "adv" || result {
                        add("syn.ut_purpose")
                    } else {
                        add("syn.ut_noun")
                    }
                }
                "ne" | "nequando" => add("syn.ne_clause"),
                "cum" | "cumque" => {
                    if subj_child {
                        add("syn.cum_clause")
                    } else {
                        add("syn.temporal")
                    }
                }
                "si" | "nisi" | "siquidem" => add("syn.conditional"),
                "quia" | "quoniam" | "quod" if t.relation == "comp" => add("syn.quod_statement"),
                "dum" | "donec" | "postquam" | "posteaquam" | "priusquam" | "antequam" | "quoadusque" => {
                    add("syn.temporal")
                }
                _ => {}
            }
        }
    }
    out
}

/// Human-readable parse of a PROIEL morphology string, e.g. "3rd sg. perfect indicative active".
pub fn describe(pos: &str, morph: &str) -> String {
    let c: Vec<char> = morph.chars().collect();
    let g = |i: usize| c.get(i).copied().unwrap_or('-');
    let mut parts: Vec<&str> = Vec::new();
    let pos_name = match pos {
        "V-" => "verb",
        "Nb" => "noun",
        "Ne" => "name",
        "A-" => "adjective",
        "Df" => "adverb",
        "Dq" => "relative adverb",
        "Du" => "question adverb",
        "C-" => "conjunction",
        "G-" => "subordinating conjunction",
        "R-" => "preposition",
        "I-" => "interjection",
        "Pp" => "personal pronoun",
        "Pd" => "demonstrative",
        "Pr" => "relative pronoun",
        "Pi" => "interrogative pronoun",
        "Px" => "indefinite pronoun",
        "Ps" => "possessive",
        "Pt" => "reflexive possessive",
        "Pk" => "reflexive pronoun",
        "Pc" => "reciprocal pronoun",
        "Ma" => "numeral",
        "Mo" => "ordinal",
        "F-" => "foreign word",
        _ => "word",
    };
    match g(0) {
        '1' => parts.push("1st"),
        '2' => parts.push("2nd"),
        '3' => parts.push("3rd"),
        _ => {}
    }
    let number = match g(1) {
        's' => "sg.",
        'p' => "pl.",
        _ => "",
    };
    if g(0) != '-' && !number.is_empty() {
        parts.push(number);
    }
    match g(2) {
        'p' => parts.push("present"),
        'i' => parts.push("imperfect"),
        'r' => parts.push("perfect"),
        'l' => parts.push("pluperfect"),
        'f' => parts.push("future"),
        't' => parts.push("future perfect"),
        _ => {}
    }
    match g(3) {
        'i' => parts.push("indicative"),
        's' => parts.push("subjunctive"),
        'm' => parts.push("imperative"),
        'n' => parts.push("infinitive"),
        'p' => parts.push("participle"),
        'd' => parts.push("gerund"),
        'g' => parts.push("gerundive"),
        'u' => parts.push("supine"),
        _ => {}
    }
    match g(4) {
        'a' => parts.push("active"),
        'p' => parts.push("passive"),
        _ => {}
    }
    match g(6) {
        'n' => parts.push("nominative"),
        'a' => parts.push("accusative"),
        'g' => parts.push("genitive"),
        'd' => parts.push("dative"),
        'b' => parts.push("ablative"),
        'v' => parts.push("vocative"),
        _ => {}
    }
    if g(0) == '-' && !number.is_empty() {
        parts.push(number);
    }
    match g(5) {
        'm' => parts.push("masc."),
        'f' => parts.push("fem."),
        'n' => parts.push("neut."),
        _ => {}
    }
    match g(7) {
        'c' => parts.push("comparative"),
        's' => parts.push("superlative"),
        _ => {}
    }
    if parts.is_empty() {
        pos_name.to_string()
    } else {
        format!("{}: {}", pos_name, parts.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok(lemma: &str, pos: &str, morph: &str, head: Option<usize>, rel: &str) -> ParseTok {
        ParseTok { lemma: lemma.into(), pos: pos.into(), morph: morph.into(), head, relation: rel.into(), empty: false }
    }

    #[test]
    fn detects_ablative_absolute() {
        // "his dictis abiit"
        let toks = vec![
            tok("hic", "Pd", "-p---nb--i", Some(1), "sub"),
            tok("dico", "V-", "-prppnb--i", Some(2), "adv"),
            tok("abeo", "V-", "3sria----i", None, "pred"),
        ];
        let s = detect(&toks);
        assert!(s.contains(&"syn.abl_absolute"));
        assert!(s.contains(&"tense.perfect"));
        assert!(s.contains(&"case.abl"));
    }

    #[test]
    fn detects_ut_purpose_and_deponent() {
        // "venit ut loqueretur"
        let toks = vec![
            tok("venio", "V-", "3sria----i", None, "pred"),
            tok("ut", "G-", "---------n", Some(0), "adv"),
            tok("loquor", "V-", "3sisp----i", Some(1), "pred"),
        ];
        let s = detect(&toks);
        assert!(s.contains(&"syn.ut_purpose"));
        assert!(s.contains(&"verb.deponent"));
        assert!(!s.contains(&"voice.passive"));
        assert!(s.contains(&"mood.subjunctive"));
    }

    #[test]
    fn describes_morphology() {
        assert_eq!(describe("V-", "3sria----i"), "verb: 3rd sg. perfect indicative active");
        assert_eq!(describe("Nb", "-s---mg--i"), "noun: genitive sg. masc.");
    }

    #[test]
    fn participle_with_sum_takes_its_tense_from_sum() {
        // "missus erat": pluperfect passive, not perfect.
        let toks = vec![tok("mitto", "V-", "-srppmn--i", Some(1), "xobj"), tok("sum", "V-", "3siia----i", None, "pred")];
        let s = detect(&toks);
        assert!(s.contains(&"syn.perf_passive"));
        assert!(s.contains(&"tense.pluperfect"));
        assert!(!s.contains(&"tense.perfect"));
        // "locutus est": deponent perfect, not a passive.
        let toks = vec![tok("loquor", "V-", "-srppmn--i", Some(1), "xobj"), tok("sum", "V-", "3spia----i", None, "pred")];
        let s = detect(&toks);
        assert!(s.contains(&"tense.perfect"));
        assert!(!s.contains(&"syn.perf_passive"));
    }

    #[test]
    fn two_word_subjunctives_count_under_cum_and_ut() {
        // "cum baptizatus esset adhaerebat": the treebank hangs esset under the participle.
        let toks = vec![
            tok("cum", "G-", "---------n", Some(3), "adv"),
            tok("baptizo", "V-", "-srppmn--i", Some(0), "pred"),
            tok("sum", "V-", "3sisa----i", Some(1), "obj"),
            tok("adhaereo", "V-", "3siia----i", None, "pred"),
        ];
        let s = detect(&toks);
        assert!(s.contains(&"syn.cum_clause"));
        assert!(!s.contains(&"syn.temporal"));
        assert!(s.contains(&"syn.perf_passive") && s.contains(&"voice.passive") && s.contains(&"tense.pluperfect"));
    }

    #[test]
    fn ita_ut_is_a_result_clause_and_ne_can_forbid() {
        // "impleverunt ita ut mergerentur"
        let toks = vec![
            tok("impleo", "V-", "3pria----i", None, "pred"),
            tok("ita", "Df", "---------n", Some(0), "adv"),
            tok("ut", "G-", "---------n", Some(1), "apos"),
            tok("mergo", "V-", "3pisp----i", Some(2), "pred"),
        ];
        let s = detect(&toks);
        assert!(s.contains(&"syn.ut_purpose") && !s.contains(&"syn.ut_noun"));
        // "ne timueritis"
        let toks = vec![tok("ne", "Df", "---------n", Some(1), "aux"), tok("timeo", "V-", "2prsa----i", None, "pred")];
        assert!(detect(&toks).contains(&"syn.ne_clause"));
    }

    #[test]
    fn helper_sum_does_not_add_its_own_tense() {
        // "scriptum erat": pluperfect passive, not an imperfect.
        let toks = vec![tok("scribo", "V-", "-srppnn--i", None, "atr"), tok("sum", "V-", "3siia----i", Some(0), "aux")];
        let s = detect(&toks);
        assert!(s.contains(&"tense.pluperfect") && !s.contains(&"tense.imperfect"));
    }

    #[test]
    fn indirect_statement_with_coordinated_subject() {
        // "dicunt non esse resurrectionem neque angelum"
        let toks = vec![
            tok("dico", "V-", "3ppia----i", None, "pred"),
            tok("sum", "V-", "--pna----i", Some(0), "comp"),
            tok("neque", "C-", "---------n", Some(1), "sub"),
            tok("resurrectio", "Nb", "-s---fa--i", Some(2), "sub"),
        ];
        assert!(detect(&toks).contains(&"syn.aci"));
    }

    #[test]
    fn semi_deponent_perfect_is_not_a_passive() {
        // "non est ausus"
        let toks = vec![tok("sum", "V-", "3spia----i", None, "pred"), tok("audeo", "V-", "-srppmn--i", Some(0), "xobj")];
        let s = detect(&toks);
        assert!(!s.contains(&"syn.perf_passive") && !s.contains(&"voice.passive"));
        assert!(s.contains(&"verb.deponent") && s.contains(&"tense.perfect"));
    }

    #[test]
    fn sees_through_coordination_under_cum() {
        // "cum esset et essent ..."
        let toks = vec![
            tok("cum", "G-", "---------n", None, "adv"),
            tok("et", "C-", "---------n", Some(0), "pred"),
            tok("sum", "V-", "3sisa----i", Some(1), "pred"),
        ];
        assert!(detect(&toks).contains(&"syn.cum_clause"));
    }

    #[test]
    fn skill_ids_are_unique() {
        for (i, a) in SKILLS.iter().enumerate() {
            assert!(SKILLS.iter().skip(i + 1).all(|b| b.id != a.id));
        }
    }
}
