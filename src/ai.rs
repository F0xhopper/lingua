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

#[derive(Debug, Clone, Deserialize)]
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

#[derive(Debug, Clone, Deserialize)]
pub struct FocusPlan {
    pub focus: Vec<String>,
    pub avoid: Vec<String>,
    pub reply: String,
}

const GRADER_SYSTEM: &str = "You are grading a learner's English translation of one Latin sentence, inside a terminal tutor for a self-taught adult who is learning to read ecclesiastical Latin. Your grading drives an adaptive learner model, so accuracy matters more than encouragement: a mistake you miss teaches the system that the learner has mastered something they have not, and a correct rendering you mark wrong sends them back over ground they know.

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

const COMPOSER_SYSTEM: &str = "You compose short Latin practice sentences for an adult learning to read ecclesiastical Latin with a terminal tutor. The learner translates each sentence into English and is graded on it, so every sentence must be correct, natural Latin with one clear meaning.

Style. Write in the plain register of the Vulgate and the liturgy: simple clauses, familiar connectives (et, autem, enim, sed), verb often late but not rigidly so. These are original practice sentences, not Scripture: do not quote or closely paraphrase biblical verses, and do not put invented words into the mouth of Christ or present them as Scripture. Everyday, historical, monastic, natural-world or narrative subjects are all fine; follow the learner's requested topic when one is given, and when it is not, choose varied subjects yourself.

Level. You are told the learner's level from 0 to 100 and given a list of the vocabulary they are likely to know. Keep each sentence within reach: build mainly from the listed lemmas, and allow at most one or two words outside the list per sentence, which should be guessable or central to the topic. Lower levels need shorter sentences (four to eight words) with one clause; higher levels can take subordinate clauses and up to about twenty words.

Targets. When focus skills are listed, make sure each sentence clearly exercises at least one of them, in a way that changes the meaning if misread, and spread the skills across the set. Never use a skill from the avoid list. Do not pile several hard constructions into one sentence unless the level is high.

Checking. Before you answer, re-read each sentence for agreement, case government, sequence of tenses and deponent forms, and correct anything doubtful. Prefer a simpler sentence you are sure of to an ambitious one you are not.

For each sentence give: the Latin without macrons and with ordinary punctuation; a clear, fairly literal English translation; the skill ids it exercises, chosen only from the list provided; a word-by-word analysis in sentence order with the form as written (without punctuation), the dictionary lemma, a short parse (for example 'verb: 3rd sg. imperfect indicative active' or 'noun: ablative pl. fem.'), and a brief English gloss of the lemma; and a one-line note on what the sentence is designed to practise.";

const FOCUS_SYSTEM: &str = "You help configure a Latin reading tutor. The learner writes, in their own words, what they want to work on or avoid. Map that onto the tutor's fixed list of grammar skills, given below as 'id: name'. Choose only ids from the list. Put skills they want more practice with in focus and skills they want left out for now in avoid; leave a list empty when nothing applies. If they mention something the list does not cover (specific vocabulary, a book, pronunciation), choose the nearest skills if any are genuinely relevant, and say plainly in the reply what the tutor cannot target. The reply is one or two sentences confirming what you set, naming the skills in plain words.";

const ASK_SYSTEM: &str = "You are a Latin tutor answering one question from an adult learner about a sentence they have just translated in a terminal tutor. You are given the sentence, a word-by-word analysis from a treebank, a reference translation, their translation and their question. Answer the question directly in plain prose, at most about 120 words, with no markdown, headings or bullet points. Refer to the Latin words themselves and explain forms by naming them and saying why they mean what they mean. If the question rests on a misunderstanding, correct it kindly and briefly.";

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
        Some(Ai { key, model: cfg.model.clone(), effort: cfg.effort.clone(), agent })
    }

    /// One Messages API request. Returns the concatenated text of the reply.
    fn call(&self, system: &str, user: &str, schema: Option<Value>, effort: &str, max_tokens: u32) -> Result<String> {
        let mut body = json!({
            "model": self.model,
            "max_tokens": max_tokens,
            "system": [{"type": "text", "text": system, "cache_control": {"type": "ephemeral"}}],
            "messages": [{"role": "user", "content": user}],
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
        let fallback = ["claude-opus-5", "claude-fable-5", "claude-sonnet-5-5"].iter().any(|p| self.model.starts_with(p));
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
            if out.is_empty() {
                bail!("The model returned an empty reply.");
            }
            return Ok(out);
        }
        Err(last)
    }

    pub fn grade(&self, ex: &Exercise, answer: &str, hints: &[String]) -> Result<Grade> {
        let ids: Vec<&str> = ex.skills.iter().map(String::as_str).collect();
        let skill_item = if ids.is_empty() { json!({"type": "string"}) } else { json!({"type": "string", "enum": ids}) };
        let schema = json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["score", "verdict", "skill_results", "errors", "missed_lemmas", "feedback", "good_translation", "from_memory_suspected"],
            "properties": {
                "score": {"type": "integer", "description": "0 to 100"},
                "verdict": {"type": "string", "enum": ["correct", "minor_errors", "major_errors", "wrong"]},
                "skill_results": {"type": "array", "items": {
                    "type": "object", "additionalProperties": false, "required": ["skill", "result"],
                    "properties": {"skill": skill_item, "result": {"type": "string", "enum": ["correct", "partial", "wrong", "not_evidenced"]}}
                }},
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
                "feedback": {"type": "string"},
                "good_translation": {"type": "string"},
                "from_memory_suspected": {"type": "boolean"}
            }
        });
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
        let text = self.call(GRADER_SYSTEM, &user, Some(schema), &self.effort, 16000)?;
        let mut g: Grade = serde_json::from_str(&text).map_err(|e| anyhow!("Could not read the grade: {e}"))?;
        g.score = g.score.clamp(0, 100);
        Ok(g)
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
        self.call(ASK_SYSTEM, &user, None, "low", 4000).map(|s| s.trim().to_string())
    }

    pub fn gloss(&self, lemma: &str, parse: &str) -> Result<String> {
        let user = format!("<lemma>{lemma}</lemma>\n<part_of_speech>{parse}</part_of_speech>");
        self.call(GLOSS_SYSTEM, &user, None, "low", 1000).map(|s| s.trim().trim_matches('"').to_string())
    }
}
