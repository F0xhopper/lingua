//! Claude API client and the four things the tutor asks of it: grade a translation,
//! compose practice sentences, turn a free-text wish into focus skills, and answer a question.
//!
//! Rust has no official Anthropic SDK, so this calls the Messages API over HTTP.

use crate::config::Config;
use crate::skills::{self, SKILLS};
use crate::store::{Exercise, Word};
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

const API_URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

#[derive(Clone)]
pub struct Ai {
    key: String,
    pub model: String,
    pub tutor_model: String,
    effort: String,
    agent: ureq::Agent,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillResult {
    pub skill: String,
    /// correct | partial | wrong | not_evidenced
    pub result: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GradeError {
    pub token_indices: Vec<i64>,
    pub latin: String,
    pub learner_wrote: String,
    pub should_be: String,
    pub explanation: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Grade {
    pub score: i64,
    pub verdict: String,
    pub skill_results: Vec<SkillResult>,
    pub errors: Vec<GradeError>,
    pub missed_lemmas: Vec<String>,
    pub feedback: String,
    pub good_translation: String,
    pub from_memory_suspected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComposedWord {
    pub form: String,
    pub lemma: String,
    pub parse: String,
    pub gloss: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Composed {
    pub latin: String,
    pub translation: String,
    pub note: String,
    pub skills: Vec<String>,
    pub words: Vec<ComposedWord>,
}

impl Composed {
    pub fn words(&self) -> Vec<Word> {
        self.words
            .iter()
            .map(|w| Word { form: w.form.clone(), lemma: w.lemma.clone(), parse: w.parse.clone(), gloss: w.gloss.clone(), ..Default::default() })
            .collect()
    }
}

/// One sentence of a passage put into easier Latin, with its words explained.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Easier {
    pub latin: String,
    pub words: Vec<ComposedWord>,
}

/// A comprehension question about a reading passage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PQuestion {
    pub question: String,
    /// 1-based number of the sentence the answer is found in, or 0 for a question on the
    /// passage as a whole.
    pub sentence: i64,
    pub answer: String,
    /// The answers to choose from, when the question is not answered in the learner's own
    /// words. One of them is `answer`.
    #[serde(default)]
    pub options: Vec<String>,
}

/// Put what the model wrote into the shape the passage asks for: at most one question on
/// the whole passage, first, with its choices in no telling order, and then up to `details`
/// questions on single sentences. One that is malformed is dropped rather than asked.
pub fn arrange_questions(all: Vec<PQuestion>, sentences: usize, details: usize) -> Vec<PQuestion> {
    use rand::seq::SliceRandom;
    let mut whole: Option<PQuestion> = None;
    let mut rest: Vec<PQuestion> = Vec::new();
    for mut q in all.into_iter().filter(|q| !q.question.trim().is_empty() && !q.answer.trim().is_empty()) {
        if q.sentence == 0 {
            q.options.dedup();
            // The model tends to put the right answer first.
            q.options.shuffle(&mut rand::thread_rng());
            if whole.is_none() && q.options.len() >= 3 && q.options.contains(&q.answer) {
                whole = Some(q);
            }
        } else if q.at().is_some_and(|i| i < sentences) && rest.len() < details && !rest.iter().any(|r| r.sentence == q.sentence) {
            q.options.clear();
            rest.push(q);
        }
    }
    whole.into_iter().chain(rest).collect()
}

impl PQuestion {
    /// Which sentence the question is about, counted from 0: none for one on the whole passage.
    pub fn at(&self) -> Option<usize> {
        usize::try_from(self.sentence - 1).ok()
    }

    /// True when the answer is chosen from a list, and so needs no judge.
    pub fn choice(&self) -> bool {
        !self.options.is_empty()
    }
}

/// The verdict on one answer to a comprehension question.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PResult {
    /// correct | partial | wrong
    pub result: String,
    pub comment: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FocusPlan {
    pub focus: Vec<String>,
    pub avoid: Vec<String>,
    pub reply: String,
}

const GRADER_SYSTEM: &str = "You are grading a learner's English translation of one Latin sentence, inside a tutor for a self-taught adult who is learning to read ecclesiastical Latin. Your grading drives an adaptive learner model, so accuracy matters more than encouragement: a mistake you miss teaches the system that the learner has mastered something they have not, and a correct rendering you mark wrong sends them back over ground they know.

You are given the Latin sentence, a word-by-word analysis from a hand-annotated treebank (trust it for lemma and morphology), a reference translation, the grammar skills this sentence exercises, any hints the learner used, and the learner's translation.

What counts as correct. Judge whether the learner understood the Latin: who did what to whom, when, and how the clauses relate. Any faithful rendering is correct, whether literal or idiomatic, in modern or archaic English. Do not penalise English style, spelling, punctuation or word order, and do not require the wording of the reference. Typos that leave the meaning clear are not errors. The Latin text has no punctuation or capitals; that is the edition, not a fault.

About the reference. The reference is the Douay-Rheims for the whole verse or verses that contain the sentence, so it often covers more than the sentence itself; grade only what the Latin sentence says. Where the reference is loose or archaic, grade against the Latin.

What counts as an error. A wrong meaning for a word; the wrong case relationship (subject taken as object, 'of' for 'to'); wrong tense, mood, voice, person or number where it changes the sense; a construction misread (an ablative absolute taken as the main clause, an indirect statement not recognised, ut + subjunctive read as 'as'); words left out; meaning added that is not in the Latin. Tense matters: 'he says' for dixit is an error, as is a perfect for an imperfect when the sense differs. Minor latitude is fine where English idiom requires it (historic presents, 'the' and 'a', singular 'you').

Scoring, 0 to 100. 95-100: fully understood. 80-94: understood, with one small slip that barely changes the sense. 60-79: the main point is right but there is a real error in one element. 35-59: partly understood; the core is damaged or more than one real error. 0-34: not understood, or mostly missing. An empty or unrelated answer scores 0.

Skill results. For each listed skill, say whether the learner's translation shows they handled it: 'correct', 'partial' (handled in one place and missed in another, or half right), 'wrong', or 'not_evidenced' when the translation gives no way to tell (for example the part of the sentence carrying that skill was omitted because of an unrelated vocabulary gap). Be strict about 'correct': it must be visible in the English.

Errors. List each distinct error once, with the indices of the Latin words involved (from the numbered analysis), what the learner wrote for them, what it should be, and a one-sentence explanation that names the form and why it means what it means (for example: 'dicebat is imperfect, so \"was saying\", not \"said\"'). Put the lemmas of words whose meaning the learner did not know into missed_lemmas, using the lemma exactly as it appears in the analysis.

Feedback. Two or three sentences addressed to the learner as 'you': first what they got right in substance, then the most important thing to fix. Plain and specific; no praise for its own sake, no exclamation marks. If the translation is fully correct, one sentence is enough.

good_translation: a clear, fairly literal modern English translation of exactly this sentence.

from_memory_suspected: true only when the learner's wording follows a familiar English Bible version in a place where the Latin says something different, or includes material from the verse that is not in this sentence, which suggests recall of the English rather than reading of the Latin.";

const WRITER_SYSTEM: &str = "You are grading a learner's Latin, inside a tutor for a self-taught adult who is learning ecclesiastical Latin. They were shown one English sentence and asked to put it into Latin. You are given the English, the Latin of the Vulgate for the same sentence with a word-by-word analysis, the grammar skills that sentence exercises, and the learner's Latin.

What counts as correct. Any grammatical Latin that says what the English says is correct. The Vulgate is one right answer, not the only one: a different word order, a synonym, a classical construction where the Vulgate has a later one (an accusative and infinitive for quia with a finite verb), or the reverse, are all correct. Ignore capitals, punctuation, macrons, and i/j and u/v spelling. A typo that leaves the form unmistakable is not an error.

What counts as an error. A wrong case, number or gender for the job the word does; a verb in the wrong person, number, tense, mood or voice; an adjective or participle that does not agree; a preposition with the wrong case; a word that does not mean what is needed; a word left out or added that changes the sense; a form that does not exist.

Scoring, 0 to 100. 95-100: correct Latin for the whole sentence. 80-94: one small slip in an ending that leaves the sense clear. 60-79: the sentence stands but one element is wrong. 35-59: more than one real error, or the main verb or its subject is wrong. 0-34: mostly not Latin, or mostly missing. An empty or unrelated answer scores 0.

Skill results. For each listed skill, say whether the learner's Latin shows they can produce it: 'correct', 'partial', 'wrong', or 'not_evidenced' when their sentence avoided it or left that part out.

Errors. List each distinct error once. In learner_wrote put the learner's own Latin words that are wrong; in should_be the corrected Latin for those words, keeping their choice of vocabulary where it was sound; in latin the matching words of the Vulgate sentence, and in token_indices the indices of those words in the analysis (empty when nothing matches). The explanation is one sentence that names the form needed and why (for example: 'the object of videt must be accusative, so discipulum, not discipulus').

Feedback. Two or three sentences addressed to the learner as 'you': what was right in substance, then the most important thing to fix. Plain and specific; no praise for its own sake, no exclamation marks. If the Latin is correct, one sentence is enough, and say so if their wording differs from the Vulgate's but is equally good.

good_translation: the learner's own sentence in correct Latin, changed as little as possible. If it was already correct, repeat it unchanged.

missed_lemmas: leave empty. from_memory_suspected: false.";

const COMPOSER_SYSTEM: &str = "You compose short Latin practice sentences for an adult learning to read ecclesiastical Latin with a tutor. The learner translates each sentence into English and is graded on it, so every sentence must be correct, natural Latin with one clear meaning.

Style. Write in the plain register of the Vulgate and the liturgy: simple clauses, familiar connectives (et, autem, enim, sed), verb often late but not rigidly so. These are original practice sentences, not Scripture: do not quote or closely paraphrase biblical verses, and do not put invented words into the mouth of Christ or present them as Scripture. Everyday, historical, monastic, natural-world or narrative subjects are all fine; follow the learner's requested topic when one is given, and when it is not, choose varied subjects yourself.

Level. You are told the learner's level from 0 to 100 and given a list of the vocabulary they are likely to know. Keep each sentence within reach: build mainly from the listed lemmas, and allow at most one or two words outside the list per sentence, which should be guessable or central to the topic. Lower levels need shorter sentences (four to eight words) with one clause; higher levels can take subordinate clauses and up to about twenty words.

Targets. When focus skills are listed, make sure each sentence clearly exercises at least one of them, in a way that changes the meaning if misread, and spread the skills across the set. Never use a skill from the avoid list. Do not pile several hard constructions into one sentence unless the level is high.

Checking. Before you answer, re-read each sentence for agreement, case government, sequence of tenses and deponent forms, and correct anything doubtful. Prefer a simpler sentence you are sure of to an ambitious one you are not.

For each sentence give: the Latin without macrons and with ordinary punctuation; a clear, fairly literal English translation; the skill ids it exercises, chosen only from the list provided; a word-by-word analysis in sentence order with the form as written (without punctuation), the dictionary lemma, a short parse (for example 'verb: 3rd sg. imperfect indicative active' or 'noun: ablative pl. fem.'), and a brief English gloss of the lemma; and a one-line note on what the sentence is designed to practise.";

const FOCUS_SYSTEM: &str = "You help configure a Latin reading tutor. The learner writes, in their own words, what they want to work on or avoid. Map that onto the tutor's fixed list of grammar skills, given below as 'id: name'. Choose only ids from the list. Put skills they want more practice with in focus and skills they want left out for now in avoid; leave a list empty when nothing applies. If they mention something the list does not cover (specific vocabulary, a book, pronunciation), choose the nearest skills if any are genuinely relevant, and say plainly in the reply what the tutor cannot target. The reply is one or two sentences confirming what you set, naming the skills in plain words.";

const ASK_SYSTEM: &str = "You are a Latin tutor answering one question from an adult learner about a sentence they have just translated in a tutor. You are given the sentence, a word-by-word analysis from a treebank, a reference translation, their translation and their question. Answer the question directly in plain prose, at most about 120 words, with no markdown, headings or bullet points. Refer to the Latin words themselves and explain forms by naming them and saying why they mean what they mean. If the question rests on a misunderstanding, correct it kindly and briefly.";

const QUESTIONS_SYSTEM: &str = "You write reading-comprehension questions for an adult learning to read ecclesiastical Latin. They have just read a short passage of consecutive Latin sentences in a tutor, with the Latin still in front of them. The questions are few, so that reading stays reading: one on the passage as a whole, and at most a couple on details.

Write every question in English. Do not quote Latin words in a question and do not give an answer away, in that question or in another. The learner often knows these stories well in English, so nothing may be answerable from general knowledge of the Bible: ask what this Latin says.

First, exactly one question on the passage as a whole, with sentence 0. It tests whether the learner followed the thread from sentence to sentence: who is speaking to whom, what is asked for or refused, what happens and in what order, what reason is given. It must need more than one sentence to answer, and it asks one thing only: it is a quick check, not a summary. Give it four options, of which exactly one is right: put the right one, word for word, in answer as well. Each option is a few words, eight at most, and states that one thing; no option may retell the passage, because the learner may be asked to translate a sentence of it afterwards. The three wrong options must each be plausible to someone who skimmed, misread one key word or form, or relied on memory of the story; none may be absurd, all four are alike in length and style, and the right one must not stand out by its wording or share a phrase the others lack.

Then the detail questions asked for, if any. Each targets one numbered sentence and must be answerable only by reading that sentence's Latin: a concrete detail as the Latin words it (who does what to whom, when, where, why, with what, what someone is told to do), turning on the grammar or a less common word, not on the gist. Prefer the harder sentences, and pass over one too thin to ask about, such as words that only introduce a speech. Do not ask about a sentence the whole-passage question turns on, and word a detail question so that it tells the learner nothing about the answer to that one. Each has a short, definite answer, given in answer; its options are an empty list. The learner answers these in their own words, and a sentence whose question they get wrong is given back to them to translate in full.";

const EASIER_SYSTEM: &str = "You rewrite a short passage of ecclesiastical Latin in easier Latin, for an adult learning to read it. The learner will read your version first and then the original, so yours is a step up to the original, not a replacement for it: the same things are said, in the same order, sentence for sentence.

Write one easier sentence for each numbered sentence, in order, and the same number of them. Keep the meaning exactly and add nothing. Make it easier in these ways, and only as far as the sentence needs:
- Put the words in a plain order: subject, then what belongs to it, then the verb and its objects. Bring together words that belong together and stand apart in the original.
- Break a long sentence into two or three short main clauses within the same item, joined by et, sed, nam, deinde or tum.
- Turn a participle phrase or an ablative absolute into a clause with a finite verb (postquam, cum, dum, quia, qui).
- Turn an accusative and infinitive into quod or quia with a finite verb.
- Supply a subject or an object the original leaves to be understood, and name who a pronoun stands for where that is unclear.
- Keep the original's own words wherever they are common. Replace a rare word with a common one of the same meaning only when there is one.
- Keep names, and anything said in direct speech as direct speech.
A sentence that is already short and plain is returned as it is.

The Latin must be correct: check every agreement, case and verb form. Use the spelling of the original (no j, consonantal u written v), with ordinary capitals and punctuation, and no long marks.

For each word of your sentence, in order, give its form as written (without punctuation), its dictionary form (lemma), a short parse such as 'noun: acc. sg. masc.' or 'verb: 3rd sg. perfect indicative active', and a short English gloss for the sense it has here.";

const CHECK_SYSTEM: &str = "You are checking a learner's answers to reading-comprehension questions about a short Latin passage they have just read. For each question you have the sentence it targets, the model answer and the learner's answer in English. Decide whether the learner understood the Latin of that sentence as far as the question tests it.

'correct': the answer shows they read the detail correctly, in any wording; extra correct detail is fine and spelling does not matter. 'partial': on the right track but missing or blurring the key detail. 'wrong': a different meaning, a guess from general knowledge that does not match what this Latin says, or no answer. Be fair but not generous: a wrong verdict sends the sentence back to be translated, which is the right outcome whenever the detail was missed.

For each answer give a comment of one sentence. When it is not fully correct, say what the Latin actually says and name the word or form that carries it. Return the verdicts in the same order as the questions.";

const TAGS_SYSTEM: &str = "You are auditing the grammar tags of a Latin reading tutor. For each numbered sentence you are given the Latin and a word-by-word analysis from a hand-annotated treebank (lemma and morphology are reliable). Decide independently which of the listed features the sentence contains, applying each definition exactly as written, and return the ids that apply for each sentence. Do not guess beyond the definitions: when a feature's definition is not met, leave it out, and when it is met, include it even if it is a minor part of the sentence. Return one entry per sentence, in order.";

/// Exact criteria for each tagged skill, used when auditing the tagging rules.
const TAG_CRITERIA: &[(&str, &str)] = &[
    ("case.gen", "a noun, adjective, pronoun, numeral or participle in the genitive"),
    ("case.dat", "a noun, adjective, pronoun, numeral or participle in the dative"),
    ("case.abl", "a noun, adjective, pronoun, numeral or participle in the ablative, with or without a preposition"),
    ("case.voc", "a noun or adjective in the vocative"),
    ("tense.imperfect", "a finite verb (indicative or subjunctive) in the imperfect"),
    ("tense.future", "a finite verb in the future"),
    ("tense.perfect", "a finite verb in the perfect, including the two-word perfect of participle + present of sum (factus est, locutus est)"),
    ("tense.pluperfect", "a finite verb in the pluperfect, including participle + imperfect of sum (missus erat)"),
    ("tense.futperf", "a finite verb in the future perfect, including participle + future of sum"),
    ("mood.subjunctive", "any verb in the subjunctive, including a two-word form whose auxiliary is subjunctive (factus esset)"),
    ("mood.imperative", "any verb in the imperative"),
    ("mood.infinitive", "any infinitive"),
    ("mood.participle", "any participle, including one that is part of a two-word verb form"),
    ("form.gerund", "a gerund"),
    ("form.gerundive", "a gerundive"),
    ("form.supine", "a supine"),
    ("voice.passive", "a verb that is passive in form and meaning, from a verb that is not deponent: a one-word finite passive or passive infinitive, or a two-word passive of participle + sum (dictum est); a participle on its own does not count"),
    ("verb.deponent", "any form of a deponent verb, or the perfect of a semi-deponent (ausus est, gavisus est)"),
    ("syn.perf_passive", "a perfect passive participle of a non-deponent verb combined with a form of sum to make a passive verb form (missus est, facta sunt, clausae essent)"),
    ("adj.comparative", "an adjective or adverb in the comparative degree"),
    ("adj.superlative", "an adjective or adverb in the superlative degree"),
    ("pron.relative", "a relative pronoun (qui, quae, quod), including a connecting relative"),
    ("pron.demonstrative", "a demonstrative: hic, ille, iste, idem, talis, or ipse used to point at something (is does not count)"),
    ("pron.reflexive", "the reflexive pronoun se/sui/sibi or the reflexive possessive suus"),
    ("pron.interrogative", "an interrogative pronoun or interrogative adverb (quis, quid, ubi, quomodo, quare, unde, numquid, nonne)"),
    ("syn.abl_absolute", "an ablative absolute: a participle in the ablative with its own subject in the ablative, standing apart from the main clause"),
    ("syn.aci", "an accusative and infinitive: an infinitive with its own subject in the accusative"),
    ("syn.quod_statement", "quia, quod or quoniam meaning 'that', introducing the content of what is said, known, seen or believed"),
    ("syn.ut_purpose", "ut with a subjunctive verb as an adverbial clause of purpose or of result (including ita ... ut, sic ... ut)"),
    ("syn.ut_noun", "ut with a subjunctive verb as the object or complement of a verb of asking, commanding, bringing about or happening"),
    ("syn.ne_clause", "ne with a subjunctive verb: a subordinate clause of negative purpose, negative request or fearing, or a main-clause prohibition (ne timueritis)"),
    ("syn.cum_clause", "the conjunction cum with a subjunctive verb"),
    ("syn.conditional", "a clause introduced by si or nisi"),
    ("syn.temporal", "a time clause introduced by dum, donec, postquam, priusquam, antequam, or by the conjunction cum with an indicative verb"),
    ("syn.indirect_question", "an indirect question: an interrogative word introducing a clause with a subjunctive verb that depends on a verb of asking, knowing, saying or the like"),
];

const GLOSS_SYSTEM: &str = "Give a short dictionary gloss, in English, for a Latin lemma as used in the Vulgate New Testament: at most eight words, the one or two commonest senses, verbs as 'to ...'. Answer with the gloss alone.";

fn skill_list(tagged_only: bool) -> String {
    SKILLS.iter().filter(|s| s.tagged || !tagged_only).map(|s| format!("{}: {}", s.id, s.name)).collect::<Vec<_>>().join("\n")
}

fn tagged_ids() -> Vec<&'static str> {
    SKILLS.iter().filter(|s| s.tagged).map(|s| s.id).collect()
}

fn describe_exercise(ex: &Exercise) -> String {
    let mut s = format!("<sentence source=\"{}\">{}</sentence>\n<analysis>\n", ex.citation, ex.text);
    for (i, w) in ex.words.iter().enumerate() {
        s.push_str(&format!("{i} | {} | lemma {} | {} | {}\n", w.form, w.lemma, w.parse, w.gloss));
    }
    s.push_str("</analysis>\n");
    s.push_str(&format!("<reference_translation>{}</reference_translation>\n", ex.reference));
    s
}

impl Ai {
    pub fn from_config(cfg: &Config) -> Option<Ai> {
        let key = cfg.api_key.clone()?;
        let agent: ureq::Agent =
            ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(180))).build().into();
        Some(Ai { key, model: cfg.model.clone(), tutor_model: cfg.tutor_model.clone(), effort: cfg.effort.clone(), agent })
    }

    /// One Messages API request. Returns the concatenated text of the reply.
    fn call(&self, system: &str, user: &str, schema: Option<Value>, effort: &str, max_tokens: u32) -> Result<String> {
        self.send(&self.model, system, json!([{"role": "user", "content": user}]), schema, effort, max_tokens)
    }

    /// A conversation with the tutor (alternating (role, text) turns ending with the
    /// learner's), streamed: `on_text` is given each piece of the answer as it
    /// arrives and returns false to stop (the learner cancelled). Returns the whole answer.
    pub fn converse_stream(&self, system: &str, turns: &[(String, String)], mut on_text: impl FnMut(&str) -> bool) -> Result<String> {
        use std::io::BufRead;
        let messages: Vec<Value> = turns.iter().map(|(role, text)| json!({"role": role, "content": text})).collect();
        let model = &self.tutor_model;
        let mut body = json!({
            "model": model,
            "max_tokens": 4000,
            "stream": true,
            "system": [{"type": "text", "text": system, "cache_control": {"type": "ephemeral"}}],
            "messages": messages,
            "output_config": {"effort": "low"},
        });
        let fallback = ["claude-opus-5", "claude-fable-5", "claude-sonnet-5-5"].iter().any(|p| model.starts_with(p));
        if fallback {
            body["fallbacks"] = json!("default");
        }
        let mut req = self.agent.post(API_URL).header("x-api-key", &self.key).header("anthropic-version", API_VERSION).header("content-type", "application/json");
        if fallback {
            req = req.header("anthropic-beta", FALLBACK_BETA);
        }
        let mut resp = req.send_json(&body).map_err(|e| anyhow!("Could not reach the Claude API: {e}"))?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let text = resp.body_mut().read_to_string().unwrap_or_default();
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let msg = v["error"]["message"].as_str().unwrap_or("no details");
            bail!("Claude API error {status}: {msg}");
        }
        let mut out = String::new();
        let reader = std::io::BufReader::new(resp.body_mut().as_reader());
        for line in reader.lines() {
            let line = line.map_err(|e| anyhow!("The reply was interrupted: {e}"))?;
            let Some(data) = line.strip_prefix("data:") else { continue };
            let v: Value = serde_json::from_str(data.trim()).unwrap_or(Value::Null);
            match v["type"].as_str() {
                Some("content_block_delta") if v["delta"]["type"] == "text_delta" => {
                    let piece = v["delta"]["text"].as_str().unwrap_or("");
                    out.push_str(piece);
                    if !on_text(piece) {
                        break;
                    }
                }
                Some("message_delta") => match v["delta"]["stop_reason"].as_str() {
                    Some("refusal") => bail!("The model declined this request."),
                    Some("max_tokens") => bail!("The reply was cut off before it finished."),
                    _ => {}
                },
                Some("error") => bail!("Claude API error: {}", v["error"]["message"].as_str().unwrap_or("no details")),
                _ => {}
            }
        }
        let out = out.trim().to_string();
        if out.is_empty() {
            bail!("The model returned an empty reply.");
        }
        Ok(out)
    }

    fn send(&self, model: &str, system: &str, messages: Value, schema: Option<Value>, effort: &str, max_tokens: u32) -> Result<String> {
        let mut body = json!({
            "model": model,
            "max_tokens": max_tokens,
            "system": [{"type": "text", "text": system, "cache_control": {"type": "ephemeral"}}],
            "messages": messages,
        });
        let mut output_config = serde_json::Map::new();
        if !effort.is_empty() {
            output_config.insert("effort".into(), json!(effort));
        }
        if let Some(schema) = schema {
            output_config.insert("format".into(), json!({"type": "json_schema", "schema": schema}));
        }
        if !output_config.is_empty() {
            body["output_config"] = Value::Object(output_config);
        }
        // Models with safety classifiers can decline a request; let the API re-run it on a fallback model.
        let fallback = ["claude-opus-5", "claude-fable-5", "claude-sonnet-5-5"].iter().any(|p| model.starts_with(p));
        if fallback {
            body["fallbacks"] = json!("default");
        }

        let mut last = anyhow!("request failed");
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_secs(2 * attempt));
            }
            let mut req = self
                .agent
                .post(API_URL)
                .header("x-api-key", &self.key)
                .header("anthropic-version", API_VERSION)
                .header("content-type", "application/json");
            if fallback {
                req = req.header("anthropic-beta", FALLBACK_BETA);
            }
            let mut resp = match req.send_json(&body) {
                Ok(r) => r,
                Err(e) => {
                    last = anyhow!("Could not reach the Claude API: {e}");
                    continue;
                }
            };
            let status = resp.status().as_u16();
            let text = resp.body_mut().read_to_string().unwrap_or_default();
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if !(200..300).contains(&status) {
                let msg = v["error"]["message"].as_str().unwrap_or("no details").to_string();
                last = match status {
                    401 | 403 => anyhow!("The Claude API rejected the key ({status}): {msg}"),
                    429 => anyhow!("Rate limited by the Claude API: {msg}"),
                    s if s >= 500 => anyhow!("The Claude API is unavailable ({s}): {msg}"),
                    s => anyhow!("Claude API error {s}: {msg}"),
                };
                if status == 429 || status >= 500 {
                    continue;
                }
                return Err(last);
            }
            match v["stop_reason"].as_str() {
                Some("refusal") => bail!("The model declined this request."),
                Some("max_tokens") => bail!("The reply was cut off before it finished."),
                _ => {}
            }
            let out: String = v["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join("");
            if std::env::var("INTERPRES_DEBUG").is_ok() {
                eprintln!("--- reply (stop_reason {}, model {}, usage {}) ---\n{out}\n---", v["stop_reason"], v["model"], v["usage"]);
            }
            if out.is_empty() {
                bail!("The model returned an empty reply.");
            }
            return Ok(out);
        }
        Err(last)
    }

    /// Grade Latin the learner wrote for an English sentence, against the Vulgate's own.
    pub fn grade_latin(&self, ex: &Exercise, answer: &str) -> Result<Grade> {
        let mut user = format!("<english>{}</english>\n", ex.reference);
        user.push_str(&describe_exercise(ex));
        user.push_str("<skills>\n");
        for id in &ex.skills {
            user.push_str(&format!("{id}: {}\n", skills::skill_name(id)));
        }
        user.push_str("</skills>\n");
        user.push_str(&format!("<learner_latin>{answer}</learner_latin>"));
        self.graded(WRITER_SYSTEM, &user, ex)
    }

    /// The shape every grade comes back in.
    fn grade_schema(ex: &Exercise) -> Value {
        let ids: Vec<&str> = ex.skills.iter().map(String::as_str).collect();
        let skill_item = if ids.is_empty() { json!({"type": "string"}) } else { json!({"type": "string", "enum": ids}) };
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["score", "verdict", "skill_results", "errors", "missed_lemmas", "feedback", "good_translation", "from_memory_suspected"],
            // Property order is the order the model writes in: the translation and the errors come
            // first so that the verdict and score follow from them.
            "properties": {
                "good_translation": {"type": "string"},
                "errors": {"type": "array", "items": {
                    "type": "object", "additionalProperties": false,
                    "required": ["token_indices", "latin", "learner_wrote", "should_be", "explanation", "kind"],
                    "properties": {
                        "token_indices": {"type": "array", "items": {"type": "integer"}},
                        "latin": {"type": "string"},
                        "learner_wrote": {"type": "string"},
                        "should_be": {"type": "string"},
                        "explanation": {"type": "string"},
                        "kind": {"type": "string", "enum": ["vocabulary", "case", "tense", "mood", "voice", "number", "person", "syntax", "omission", "addition", "other"]}
                    }
                }},
                "missed_lemmas": {"type": "array", "items": {"type": "string"}},
                "skill_results": {"type": "array", "items": {
                    "type": "object", "additionalProperties": false, "required": ["skill", "result"],
                    "properties": {"skill": skill_item, "result": {"type": "string", "enum": ["correct", "partial", "wrong", "not_evidenced"]}}
                }},
                "from_memory_suspected": {"type": "boolean"},
                "feedback": {"type": "string"},
                "verdict": {"type": "string", "enum": ["correct", "minor_errors", "major_errors", "wrong"]},
                "score": {"type": "integer", "description": "0 to 100"}
            }
        })
    }

    pub fn grade(&self, ex: &Exercise, answer: &str, hints: &[String]) -> Result<Grade> {
        let mut user = describe_exercise(ex);
        user.push_str("<skills>\n");
        for id in &ex.skills {
            user.push_str(&format!("{id}: {}\n", skills::skill_name(id)));
        }
        user.push_str("</skills>\n");
        if !hints.is_empty() {
            user.push_str(&format!("<hints_used>The learner looked up: {}</hints_used>\n", hints.join(", ")));
        }
        if ex.source == crate::store::Source::Generated {
            user.push_str("<note>This is a composed practice sentence, and the reference translation is the composer's own.</note>\n");
        }
        user.push_str(&format!("<learner_translation>{answer}</learner_translation>"));
        self.graded(GRADER_SYSTEM, &user, ex)
    }

    fn graded(&self, system: &str, user: &str, ex: &Exercise) -> Result<Grade> {
        let schema = Self::grade_schema(ex);
        // Now and then a reply comes back as a well-formed but empty grade (score 0, no feedback,
        // no skill results). Recording that would wrongly mark the learner down, so it is
        // rejected and asked for once more.
        for _ in 0..2 {
            let text = self.call(system, user, Some(schema.clone()), &self.effort, 16000)?;
            let mut g: Grade = serde_json::from_str(&text).map_err(|e| anyhow!("Could not read the grade: {e}"))?;
            g.score = g.score.clamp(0, 100);
            let hollow = g.feedback.trim().is_empty() || (g.skill_results.is_empty() && !ex.skills.is_empty());
            if !hollow {
                return Ok(g);
            }
        }
        bail!("The grader returned an empty grade twice.")
    }

    pub fn compose(&self, topic: &str, ability: f64, focus: &[String], avoid: &[String], vocab: &[String], n: usize) -> Result<Vec<Composed>> {
        let schema = json!({
            "type": "object", "additionalProperties": false, "required": ["sentences"],
            "properties": {"sentences": {"type": "array", "items": {
                "type": "object", "additionalProperties": false,
                "required": ["latin", "translation", "note", "skills", "words"],
                "properties": {
                    "latin": {"type": "string"},
                    "translation": {"type": "string"},
                    "note": {"type": "string"},
                    "skills": {"type": "array", "items": {"type": "string", "enum": tagged_ids()}},
                    "words": {"type": "array", "items": {
                        "type": "object", "additionalProperties": false, "required": ["form", "lemma", "parse", "gloss"],
                        "properties": {"form": {"type": "string"}, "lemma": {"type": "string"}, "parse": {"type": "string"}, "gloss": {"type": "string"}}
                    }}
                }
            }}}
        });
        let names = |ids: &[String]| {
            if ids.is_empty() {
                "none".to_string()
            } else {
                ids.iter().map(|i| format!("{i} ({})", skills::skill_name(i))).collect::<Vec<_>>().join(", ")
            }
        };
        let user = format!(
            "<request>Compose {n} sentences.</request>\n<topic>{}</topic>\n<level>{:.0} of 100 ({})</level>\n<focus_skills>{}</focus_skills>\n<avoid_skills>{}</avoid_skills>\n<available_skill_ids>\n{}\n</available_skill_ids>\n<known_vocabulary>{}</known_vocabulary>",
            if topic.trim().is_empty() { "No topic given: choose varied subjects." } else { topic.trim() },
            ability,
            crate::learner::level_label(ability),
            names(focus),
            names(avoid),
            skill_list(true),
            vocab.join(" "),
        );
        let text = self.call(COMPOSER_SYSTEM, &user, Some(schema), "high", 16000)?;
        let v: Value = serde_json::from_str(&text).map_err(|e| anyhow!("Could not read the composed sentences: {e}"))?;
        let list: Vec<Composed> = serde_json::from_value(v["sentences"].clone()).map_err(|e| anyhow!("Could not read the composed sentences: {e}"))?;
        if list.is_empty() {
            bail!("No sentences were composed.");
        }
        Ok(list)
    }

    pub fn plan_focus(&self, wish: &str) -> Result<FocusPlan> {
        let ids = tagged_ids();
        let schema = json!({
            "type": "object", "additionalProperties": false, "required": ["focus", "avoid", "reply"],
            "properties": {
                "focus": {"type": "array", "items": {"type": "string", "enum": ids}},
                "avoid": {"type": "array", "items": {"type": "string", "enum": ids}},
                "reply": {"type": "string"}
            }
        });
        let user = format!("<skills>\n{}\n</skills>\n<learner_request>{}</learner_request>", skill_list(true), wish);
        let text = self.call(FOCUS_SYSTEM, &user, Some(schema), "low", 4000)?;
        serde_json::from_str(&text).map_err(|e| anyhow!("Could not read the focus plan: {e}"))
    }

    pub fn ask(&self, ex: &Exercise, answer: &str, question: &str) -> Result<String> {
        let user = format!("{}<learner_translation>{answer}</learner_translation>\n<question>{question}</question>", describe_exercise(ex));
        // The same kind of question the tutor answers, so the same model answers it.
        self.send(&self.tutor_model, ASK_SYSTEM, json!([{"role": "user", "content": user}]), None, "low", 4000).map(|s| s.trim().to_string())
    }

    fn describe_passage(sents: &[Exercise]) -> String {
        let mut s = String::from("<passage>\n");
        for (i, ex) in sents.iter().enumerate() {
            s.push_str(&format!("<sentence n=\"{}\" source=\"{}\">\n{}\n", i + 1, ex.citation, ex.text));
            for w in &ex.words {
                s.push_str(&format!("  {} | lemma {} | {} | {}\n", w.form, w.lemma, w.parse, w.gloss));
            }
            s.push_str(&format!("  reference for the verse: {}\n</sentence>\n", ex.reference));
        }
        s.push_str("</passage>\n");
        s
    }

    /// Comprehension questions on a passage: one on the passage as a whole, answered by
    /// choosing, and then `n` on details, each tied to one sentence and answered in words.
    pub fn passage_questions(&self, sents: &[Exercise], n: usize) -> Result<Vec<PQuestion>> {
        let schema = json!({
            "type": "object", "additionalProperties": false, "required": ["questions"],
            "properties": {"questions": {"type": "array", "items": {
                "type": "object", "additionalProperties": false, "required": ["question", "sentence", "answer", "options"],
                "properties": {"question": {"type": "string"}, "sentence": {"type": "integer"}, "answer": {"type": "string"}, "options": {"type": "array", "items": {"type": "string"}}}
            }}}
        });
        let details = match n {
            0 => "no detail questions".to_string(),
            1 => "one detail question".to_string(),
            n => format!("{n} detail questions, each on a different sentence"),
        };
        let user = format!("{}<request>Write the question on the whole passage, and {details}.</request>", Self::describe_passage(sents));
        let text = self.call(QUESTIONS_SYSTEM, &user, Some(schema), "medium", 8000)?;
        let v: Value = serde_json::from_str(&text).map_err(|e| anyhow!("Could not read the questions: {e}"))?;
        let all: Vec<PQuestion> = serde_json::from_value(v["questions"].clone()).map_err(|e| anyhow!("Could not read the questions: {e}"))?;
        let qs = arrange_questions(all, sents.len(), n);
        if qs.is_empty() {
            bail!("No questions were written.");
        }
        Ok(qs)
    }

    /// The passage in easier Latin, one sentence for each of the original's.
    pub fn easier(&self, sents: &[Exercise]) -> Result<Vec<Easier>> {
        let schema = json!({
            "type": "object", "additionalProperties": false, "required": ["sentences"],
            "properties": {"sentences": {"type": "array", "items": {
                "type": "object", "additionalProperties": false, "required": ["latin", "words"],
                "properties": {
                    "latin": {"type": "string"},
                    "words": {"type": "array", "items": {
                        "type": "object", "additionalProperties": false, "required": ["form", "lemma", "parse", "gloss"],
                        "properties": {"form": {"type": "string"}, "lemma": {"type": "string"}, "parse": {"type": "string"}, "gloss": {"type": "string"}}
                    }}
                }
            }}}
        });
        let user = format!("{}<request>Rewrite these {} sentences in easier Latin, one for each.</request>", Self::describe_passage(sents), sents.len());
        let text = self.call(EASIER_SYSTEM, &user, Some(schema), "medium", 16000)?;
        let v: Value = serde_json::from_str(&text).map_err(|e| anyhow!("Could not read the easier version: {e}"))?;
        let list: Vec<Easier> = serde_json::from_value(v["sentences"].clone()).map_err(|e| anyhow!("Could not read the easier version: {e}"))?;
        if list.len() != sents.len() || list.iter().any(|e| e.latin.trim().is_empty()) {
            bail!("The easier version did not match the passage.");
        }
        Ok(list)
    }

    /// Judge the learner's answers to passage questions, in order.
    pub fn check_answers(&self, sents: &[Exercise], qs: &[PQuestion], answers: &[String]) -> Result<Vec<PResult>> {
        let schema = json!({
            "type": "object", "additionalProperties": false, "required": ["results"],
            "properties": {"results": {"type": "array", "items": {
                "type": "object", "additionalProperties": false, "required": ["comment", "result"],
                "properties": {"comment": {"type": "string"}, "result": {"type": "string", "enum": ["correct", "partial", "wrong"]}}
            }}}
        });
        let mut user = Self::describe_passage(sents);
        user.push_str("<questions>\n");
        for (i, q) in qs.iter().enumerate() {
            user.push_str(&format!(
                "<question n=\"{}\" sentence=\"{}\">\n{}\nModel answer: {}\nLearner's answer: {}\n</question>\n",
                i + 1,
                q.sentence,
                q.question,
                q.answer,
                answers.get(i).map(String::as_str).unwrap_or("")
            ));
        }
        user.push_str("</questions>");
        // A short answer set beside a model answer is a small judgement: the faster model
        // makes it, so the learner is not kept waiting between reading and going on.
        let text = self.send(&self.tutor_model, CHECK_SYSTEM, json!([{"role": "user", "content": user}]), Some(schema), "low", 4000)?;
        let v: Value = serde_json::from_str(&text).map_err(|e| anyhow!("Could not read the verdicts: {e}"))?;
        let res: Vec<PResult> = serde_json::from_value(v["results"].clone()).map_err(|e| anyhow!("Could not read the verdicts: {e}"))?;
        if res.len() != qs.len() {
            bail!("The checker returned {} verdicts for {} questions.", res.len(), qs.len());
        }
        Ok(res)
    }

    /// Independent judgement of which tagged skills each sentence contains, for auditing the rules.
    pub fn judge_tags(&self, sents: &[Exercise]) -> Result<Vec<Vec<String>>> {
        let ids: Vec<&str> = TAG_CRITERIA.iter().map(|c| c.0).collect();
        let schema = json!({
            "type": "object", "additionalProperties": false, "required": ["sentences"],
            "properties": {"sentences": {"type": "array", "items": {
                "type": "object", "additionalProperties": false, "required": ["n", "features"],
                "properties": {"n": {"type": "integer"}, "features": {"type": "array", "items": {"type": "string", "enum": ids}}}
            }}}
        });
        let mut user = String::from("<features>\n");
        for (id, crit) in TAG_CRITERIA {
            user.push_str(&format!("{id}: {crit}\n"));
        }
        user.push_str("</features>\n");
        for (i, ex) in sents.iter().enumerate() {
            user.push_str(&format!("<sentence n=\"{}\">\n{}\n", i + 1, ex.text));
            for w in &ex.words {
                user.push_str(&format!("  {} | lemma {} | {}\n", w.form, w.lemma, w.parse));
            }
            user.push_str("</sentence>\n");
        }
        let text = self.call(TAGS_SYSTEM, &user, Some(schema), "medium", 16000)?;
        let v: Value = serde_json::from_str(&text).map_err(|e| anyhow!("Could not read the tag audit: {e}"))?;
        let mut out = vec![Vec::new(); sents.len()];
        for item in v["sentences"].as_array().into_iter().flatten() {
            let n = item["n"].as_i64().unwrap_or(0);
            if n >= 1 && (n as usize) <= sents.len() {
                out[n as usize - 1] = item["features"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(String::from)).collect();
            }
        }
        Ok(out)
    }

    pub fn gloss(&self, lemma: &str, parse: &str) -> Result<String> {
        let user = format!("<lemma>{lemma}</lemma>\n<part_of_speech>{parse}</part_of_speech>");
        self.call(GLOSS_SYSTEM, &user, None, "low", 1000).map(|s| s.trim().trim_matches('"').to_string())
    }
}
