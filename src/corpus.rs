//! One-off corpus builder: downloads the sources and writes `corpus.db`.
//!
//! Sources (downloaded to the data directory, never committed):
//! - PROIEL treebank, Jerome's Vulgate NT (CC BY-NC-SA): lemmas, morphology, syntax.
//! - Douay-Rheims Challoner (public domain): reference translation, aligned by verse.
//! - Collatinus `lemmes.en` / `lemmes.la` (GPL): short English glosses.

use crate::paths;
use crate::skills::{self, ParseTok};
use anyhow::{anyhow, bail, Context, Result};
use quick_xml::events::Event;
use quick_xml::Reader;
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

const SOURCES: &[(&str, &str)] = &[
    ("latin-nt.xml", "https://raw.githubusercontent.com/proiel/proiel-treebank/master/latin-nt.xml"),
    ("DRC.json", "https://raw.githubusercontent.com/scrollmapper/bible_databases/master/formats/json/DRC.json"),
    ("lemmes.en", "https://raw.githubusercontent.com/biblissima/collatinus/master/bin/data/lemmes.en"),
    ("lemmes.la", "https://raw.githubusercontent.com/biblissima/collatinus/master/bin/data/lemmes.la"),
];

/// PROIEL book code, display name, Douay-Rheims book name.
pub const BOOKS: &[(&str, &str, &str)] = &[
    ("MATT", "Matthew", "Matthew"),
    ("MARK", "Mark", "Mark"),
    ("LUKE", "Luke", "Luke"),
    ("JOHN", "John", "John"),
    ("ACTS", "Acts", "Acts"),
    ("ROM", "Romans", "Romans"),
    ("1COR", "1 Corinthians", "I Corinthians"),
    ("2COR", "2 Corinthians", "II Corinthians"),
    ("GAL", "Galatians", "Galatians"),
    ("EPH", "Ephesians", "Ephesians"),
    ("PHIL", "Philippians", "Philippians"),
    ("COL", "Colossians", "Colossians"),
    ("1THESS", "1 Thessalonians", "I Thessalonians"),
    ("2THESS", "2 Thessalonians", "II Thessalonians"),
    ("1TIM", "1 Timothy", "I Timothy"),
    ("2TIM", "2 Timothy", "II Timothy"),
    ("TIT", "Titus", "Titus"),
    ("PHILEM", "Philemon", "Philemon"),
    ("HEB", "Hebrews", "Hebrews"),
    ("JAS", "James", "James"),
    ("1PET", "1 Peter", "I Peter"),
    ("2PET", "2 Peter", "II Peter"),
    ("1JOHN", "1 John", "I John"),
    ("2JOHN", "2 John", "II John"),
    ("3JOHN", "3 John", "III John"),
    ("JUDE", "Jude", "Jude"),
    ("REV", "Revelation", "Revelation of John"),
];

/// Glosses for very common words where the dictionary's first sense misleads.
const GLOSS_OVERRIDES: &[(&str, &str)] = &[
    ("qui", "who, which, that"),
    ("quis", "who? what?; anyone, anything (after si, ne)"),
    ("is", "he, she, it; this, that"),
    ("hic", "this; he, she, it"),
    ("ille", "that; he, she, it"),
    ("ipse", "himself, herself, itself; the very"),
    ("sum", "to be"),
    ("et", "and; also, even"),
    ("in", "in, on (+ abl.); into, against (+ acc.)"),
    ("ad", "to, towards, at (+ acc.)"),
    ("a", "from, by (+ abl.)"),
    ("ab", "from, by (+ abl.)"),
    ("ex", "out of, from (+ abl.)"),
    ("e", "out of, from (+ abl.)"),
    ("de", "from, down from; about (+ abl.)"),
    ("cum", "with (+ abl.); when, since, although"),
    ("ut", "that, in order that (+ subj.); as, when (+ indic.)"),
    ("ne", "lest, that ... not"),
    ("non", "not"),
    ("si", "if"),
    ("quia", "because; that"),
    ("quoniam", "because, since; that"),
    ("quod", "because; that; which"),
    ("dico", "to say, speak, tell"),
    ("ego", "I"),
    ("tu", "you (sg.)"),
    ("nos", "we"),
    ("vos", "you (pl.)"),
    ("sui", "himself, herself, themselves"),
    ("suus", "his own, her own, their own"),
    ("meus", "my"),
    ("tuus", "your (sg.)"),
    ("noster", "our"),
    ("vester", "your (pl.)"),
    ("autem", "but, however, and (never first word)"),
    ("enim", "for (never first word)"),
    ("ergo", "therefore, so"),
    ("sed", "but"),
    ("omnis", "all, every"),
    ("facio", "to do, make"),
    ("deus", "God, a god"),
    ("dominus", "lord, master; the Lord"),
    ("homo", "man, human being"),
    ("venio", "to come"),
    ("video", "to see"),
    ("do", "to give"),
    ("habeo", "to have, hold"),
    ("eo", "to go"),
    ("volo", "to wish, want, be willing"),
    ("possum", "to be able, can"),
    ("fio", "to become, be made, happen"),
    ("per", "through, by means of (+ acc.)"),
    ("pro", "for, on behalf of, instead of (+ abl.)"),
    ("super", "over, above, upon"),
    ("sicut", "just as, like"),
    ("nam", "for"),
    ("vel", "or"),
    ("aut", "or"),
    ("neque", "and not, neither, nor"),
    ("nec", "and not, neither, nor"),
    ("iam", "now, already"),
    ("tunc", "then"),
    ("ecce", "behold, look"),
    ("amen", "amen, truly"),
    ("unus", "one"),
    ("alius", "another, other"),
    ("multus", "much, many"),
    ("magnus", "great, large"),
    ("os", "mouth; bone"),
    ("quam", "than; how; as"),
    ("caelum", "heaven, sky"),
    ("credo", "to believe, trust (+ dat.)"),
    ("que", "and (attached to the end of a word)"),
    ("met", "-self (emphatic ending: semetipsum)"),
    ("sic", "thus, so, in this way"),
    ("nihil", "nothing"),
    ("oportet", "it is necessary, one must"),
    ("coepi", "to have begun, began"),
    ("salvus", "safe, saved, whole"),
    ("baptizo", "to baptise"),
    ("eicio", "to cast out, throw out"),
    ("iudico", "to judge"),
    ("iudicium", "judgement"),
    ("iustitia", "justice, righteousness"),
    ("iustus", "just, righteous"),
    ("iustifico", "to justify, make righteous"),
    ("evangelium", "gospel, good news"),
    ("evangelizo", "to preach the gospel"),
    ("apostolus", "apostle"),
    ("propheta", "prophet"),
    ("iudaei", "the Jews, Judaeans"),
    ("pharisaeus", "Pharisee"),
    ("sabbatum", "the Sabbath"),
    ("daemonium", "demon, evil spirit"),
    ("synagoga", "synagogue"),
    ("nonne", "is it not? (expects yes)"),
    ("numquid", "surely not? (expects no)"),
    ("crucifigo", "to crucify"),
    ("assumo", "to take up, take along"),
    ("novissimus", "last, latest"),
    ("tribulatio", "tribulation, distress"),
    ("parabola", "parable, comparison"),
    ("peccator", "sinner"),
    ("peccatum", "sin"),
    ("resurrectio", "resurrection"),
    ("thronus", "throne"),
    ("affero", "to bring to, carry"),
    ("simul", "together, at the same time"),
    ("iubeo", "to order, command"),
    ("scandalizo", "to cause to stumble, scandalise"),
    ("blasphemo", "to blaspheme"),
    ("pascha", "Passover, Pasch"),
    ("circumcisio", "circumcision"),
    ("spiritus", "spirit; breath, wind"),
    ("aio", "to say (ait = he says, said)"),
    ("christus", "Christ, the Anointed"),
    ("iesus", "Jesus"),
    ("angelus", "angel, messenger"),
    ("ecclesia", "church, assembly"),
    ("gratia", "grace, favour; thanks"),
    ("fides", "faith, trust"),
    ("gentes", "the nations, Gentiles"),
    ("gens", "nation, people; (pl.) the Gentiles"),
    ("saeculum", "age, world; (in saecula) for ever"),
    ("testimonium", "witness, testimony"),
    ("mundus", "world; clean"),
    ("caro", "flesh"),
    ("anima", "soul, life"),
    ("turba", "crowd"),
    ("discipulus", "disciple, pupil"),
    ("benedico", "to bless"),
    ("manduco", "to eat"),
    ("princeps", "chief, ruler, leader"),
    ("sacerdos", "priest"),
    ("scriba", "scribe"),
    ("lex", "law"),
    ("regnum", "kingdom"),
];

struct RawTok {
    form: Option<String>,
    lemma: String,
    pos: String,
    morph: String,
    head_id: Option<i64>,
    relation: String,
    cite: String,
    after: String,
    id: i64,
}

struct Sent {
    book: usize,
    chapter: i64,
    v0: i64,
    v1: i64,
    text: String,
    /// For each real token: true when no space follows it.
    glue: Vec<bool>,
    toks: Vec<RawTok>,
    parse: Vec<ParseTok>,
    skills: Vec<&'static str>,
    raw_difficulty: f64,
}

fn download(dir: &Path, force: bool) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(300)))
        .build()
        .into();
    for (name, url) in SOURCES {
        let path = dir.join(name);
        if path.exists() && !force {
            continue;
        }
        eprintln!("  downloading {name}");
        let mut resp = agent.get(*url).call().with_context(|| format!("fetching {url}"))?;
        let tmp = dir.join(format!("{name}.part"));
        let mut out = File::create(&tmp)?;
        std::io::copy(&mut resp.body_mut().as_reader(), &mut out)?;
        std::fs::rename(tmp, path)?;
    }
    Ok(())
}

fn strip_homonym(lemma: &str) -> String {
    lemma.split('#').next().unwrap_or(lemma).to_string()
}

fn parse_cite(c: &str) -> Option<(String, i64, i64)> {
    // "MATT 1.1"
    let (book, rest) = c.split_once(' ')?;
    let (ch, v) = rest.split_once('.')?;
    Some((book.to_string(), ch.trim().parse().ok()?, v.trim().parse().ok()?))
}

fn parse_treebank(path: &Path) -> Result<Vec<Vec<RawTok>>> {
    let mut reader = Reader::from_reader(BufReader::new(File::open(path)?));
    let mut buf = Vec::new();
    let mut sentences: Vec<Vec<RawTok>> = Vec::new();
    let mut cur: Option<Vec<RawTok>> = None;
    loop {
        let ev = reader.read_event_into(&mut buf)?;
        match &ev {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e) => {
                let name = e.name().into_inner();
                match name {
                    "sentence" => {
                        let mut reviewed = false;
                        for a in e.attributes().flatten() {
                            if a.key.into_inner() == "status" {
                                let v = &a.value[..];
                                reviewed = v == "reviewed" || v == "annotated";
                            }
                        }
                        cur = if reviewed { Some(Vec::new()) } else { None };
                    }
                    "token" => {
                        if let Some(list) = cur.as_mut() {
                            let mut t = RawTok {
                                form: None,
                                lemma: String::new(),
                                pos: String::new(),
                                morph: String::new(),
                                head_id: None,
                                relation: String::new(),
                                cite: String::new(),
                                after: String::new(),
                                id: 0,
                            };
                            for a in e.attributes().flatten() {
                                let raw = a.value.to_string();
                                let v = quick_xml::escape::unescape(&raw).map(|c| c.to_string()).unwrap_or(raw);
                                match a.key.into_inner() {
                                    "id" => t.id = v.parse().unwrap_or(0),
                                    "form" => t.form = Some(v),
                                    "lemma" => t.lemma = strip_homonym(&v),
                                    "part-of-speech" => t.pos = v,
                                    "morphology" => t.morph = v,
                                    "head-id" => t.head_id = v.parse().ok(),
                                    "relation" => t.relation = v,
                                    "citation-part" => t.cite = v,
                                    "presentation-after" => t.after = v,
                                    _ => {}
                                }
                            }
                            list.push(t);
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) => {
                if e.name().into_inner() == "sentence" {
                    if let Some(list) = cur.take() {
                        sentences.push(list);
                    }
                }
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(sentences)
}

fn load_glosses(dir: &Path) -> Result<HashMap<String, String>> {
    // Frequency of each Collatinus entry, to choose between homonyms (dico / dico2).
    let mut freq: HashMap<String, i64> = HashMap::new();
    for line in std::fs::read_to_string(dir.join("lemmes.la"))?.lines() {
        if line.starts_with('!') {
            continue;
        }
        if let Some((key, rest)) = line.split_once('|') {
            let key = key.split('=').next().unwrap_or(key).to_string();
            let f = rest.rsplit('|').next().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
            freq.insert(key, f);
        }
    }
    let mut best: HashMap<String, (i64, String)> = HashMap::new();
    for line in std::fs::read_to_string(dir.join("lemmes.en"))?.lines() {
        if line.starts_with('!') {
            continue;
        }
        let Some((key, gloss)) = line.split_once(':') else { continue };
        let base = key.trim_end_matches(|c: char| c.is_ascii_digit()).to_lowercase().replace('j', "i");
        let f = freq.get(key).copied().unwrap_or(0);
        let short = shorten(gloss.trim().trim_start_matches('-').trim());
        if short.is_empty() {
            continue;
        }
        match best.get(&base) {
            Some((bf, _)) if *bf >= f => {}
            _ => {
                best.insert(base, (f, short));
            }
        }
    }
    let mut out: HashMap<String, String> = best.into_iter().map(|(k, (_, g))| (k, g)).collect();
    for (k, g) in GLOSS_OVERRIDES {
        out.insert(k.to_string(), g.to_string());
    }
    Ok(out)
}

/// What kind of word a dictionary entry is, as far as telling homonyms apart needs:
/// "labor" the noun (work) from "labor" the verb (to slip), whose vowels differ.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Verb,
    Noun,
    Adjective,
    Other,
}

/// The kind of a word-list entry, from its short description ("i, m.", "as, are", "a, um").
fn entry_kind(description: &str) -> Kind {
    let d = description.trim();
    let has = |needles: &[&str]| d.split([' ', ',']).any(|w| needles.contains(&w));
    if has(&["m.", "f.", "n.", "npr.", "pl."]) {
        Kind::Noun
    } else if has(&["are", "ere", "ire", "ari", "eri", "iri", "i", "esse", "isse", "-"]) && !d.starts_with("a,") {
        Kind::Verb
    } else if d.starts_with("a, um") || d.starts_with("is, e") || d.contains("adj") || d.starts_with("ra, rum") || d.starts_with("era, erum") {
        Kind::Adjective
    } else {
        Kind::Other
    }
}

/// The kind of a treebank word, from its part of speech.
fn pos_kind(pos: &str) -> Kind {
    match pos {
        "V-" => Kind::Verb,
        "Nb" | "Ne" => Kind::Noun,
        "A-" => Kind::Adjective,
        _ => Kind::Other,
    }
}

/// Dictionary forms with their long vowels marked, from the same word list as the glosses:
/// "dico" becomes "dīco". Short marks are dropped, since a vowel left bare reads as short.
/// Every entry is kept, with its kind and frequency, so that homonyms can be told apart.
fn load_macrons(dir: &Path) -> Result<HashMap<String, Vec<(Kind, i64, String)>>> {
    let mut all: HashMap<String, Vec<(Kind, i64, String)>> = HashMap::new();
    for line in std::fs::read_to_string(dir.join("lemmes.la"))?.lines() {
        if line.starts_with('!') {
            continue;
        }
        let fields: Vec<&str> = line.split('|').collect();
        if fields.len() < 5 {
            continue;
        }
        let marked = fields[0].split('=').next().unwrap_or(fields[0]).trim_end_matches(|c: char| c.is_ascii_digit());
        let f: i64 = fields.last().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        // The treebank writes i for j throughout.
        let long = with_macrons(marked).replace('j', "i").replace('J', "I");
        let base = plain(&long).to_lowercase();
        if !base.is_empty() {
            all.entry(base).or_default().push((entry_kind(fields[4]), f, long));
        }
    }
    Ok(all)
}

/// Drop the marks for short vowels and keep those for long ones.
fn with_macrons(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ă' => 'a', 'ĕ' => 'e', 'ĭ' => 'i', 'ŏ' => 'o', 'ŭ' => 'u',
            'Ă' => 'A', 'Ĕ' => 'E', 'Ĭ' => 'I', 'Ŏ' => 'O', 'Ŭ' => 'U',
            c => c,
        })
        .filter(|c| *c != '\u{306}')
        .collect()
}

/// The same word with no marks at all.
pub fn plain(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ā' => 'a', 'ē' => 'e', 'ī' => 'i', 'ō' => 'o', 'ū' => 'u', 'ȳ' => 'y',
            'Ā' => 'A', 'Ē' => 'E', 'Ī' => 'I', 'Ō' => 'O', 'Ū' => 'U', 'Ȳ' => 'Y',
            c => c,
        })
        .filter(|c| *c != '\u{304}')
        .collect()
}

/// The dictionary form of a treebank lemma with its long vowels marked, or "" when the
/// word list does not have it or it has none to mark. Among homonyms the one of the same
/// kind of word is taken, then the commonest. The lemma's own capital is kept.
fn macron_for(macrons: &HashMap<String, Vec<(Kind, i64, String)>>, lemma: &str, pos: &str) -> String {
    let key = lemma.to_lowercase().replace('j', "i").replace(['(', ')'], "");
    let kind = pos_kind(pos);
    let Some((_, _, long)) = macrons.get(&key).and_then(|list| list.iter().max_by_key(|(k, f, _)| (*k == kind, *f))) else { return String::new() };
    if plain(long) == *long {
        return String::new();
    }
    if lemma.chars().next().map(char::is_uppercase).unwrap_or(false) {
        let mut c = long.chars();
        return c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    }
    long.to_lowercase()
}

/// Keep the first two senses of a dictionary gloss.
fn shorten(gloss: &str) -> String {
    let senses: Vec<&str> = gloss.split(';').map(str::trim).filter(|s| !s.is_empty() && !s.starts_with('[')).collect();
    let mut s = senses.iter().take(2).cloned().collect::<Vec<_>>().join("; ");
    if s.chars().count() > 70 {
        s = s.chars().take(69).collect::<String>() + "…";
    }
    s
}

fn gloss_for(glosses: &HashMap<String, String>, lemma: &str, pos: &str) -> String {
    let key = lemma.to_lowercase().replace('j', "i");
    // Lemmas such as "appr(eh)endo" are tried with and without the bracketed letters.
    let with = key.replace(['(', ')'], "");
    let mut without = String::new();
    let mut depth = 0;
    for ch in key.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth == 0 => without.push(ch),
            _ => {}
        }
    }
    for k in [&key, &with, &without] {
        if let Some(g) = glosses.get(k) {
            return g.clone();
        }
    }
    if pos == "Ne" {
        return format!("{lemma} (name)");
    }
    String::new()
}

fn load_douay(path: &Path) -> Result<HashMap<(String, i64, i64), String>> {
    let v: serde_json::Value = serde_json::from_reader(BufReader::new(File::open(path)?))?;
    let mut out = HashMap::new();
    for b in v["books"].as_array().ok_or_else(|| anyhow!("unexpected Douay-Rheims format"))? {
        let name = b["name"].as_str().unwrap_or("").to_string();
        for ch in b["chapters"].as_array().into_iter().flatten() {
            let c = ch["chapter"].as_i64().unwrap_or(0);
            for vs in ch["verses"].as_array().into_iter().flatten() {
                out.insert((name.clone(), c, vs["verse"].as_i64().unwrap_or(0)), vs["text"].as_str().unwrap_or("").to_string());
            }
        }
    }
    Ok(out)
}

fn is_content(pos: &str) -> bool {
    matches!(pos, "Nb" | "V-" | "A-" | "Df")
}

pub fn build(force: bool) -> Result<()> {
    let raw = paths::raw_dir();
    eprintln!("Fetching sources into {}", raw.display());
    download(&raw, force)?;

    eprintln!("Parsing treebank");
    let parsed = parse_treebank(&raw.join("latin-nt.xml"))?;
    let glosses = load_glosses(&raw)?;
    let macrons = load_macrons(&raw)?;
    let douay = load_douay(&raw.join("DRC.json"))?;
    let book_idx: HashMap<&str, usize> = BOOKS.iter().enumerate().map(|(i, b)| (b.0, i)).collect();

    // Lemma frequencies over every reviewed sentence.
    let mut freq: HashMap<String, (i64, String)> = HashMap::new();
    for s in &parsed {
        for t in s.iter().filter(|t| t.form.is_some()) {
            let e = freq.entry(t.lemma.clone()).or_insert((0, t.pos.clone()));
            e.0 += 1;
        }
    }
    let mut ranked: Vec<(&String, &(i64, String))> = freq.iter().collect();
    ranked.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
    let rank: HashMap<String, i64> = ranked.iter().enumerate().map(|(i, (l, _))| ((*l).clone(), i as i64 + 1)).collect();

    let mut sents: Vec<Sent> = Vec::new();
    for raw_toks in parsed {
        let real = raw_toks.iter().filter(|t| t.form.is_some()).count();
        if !(3..=45).contains(&real) {
            continue;
        }
        let cites: Vec<(String, i64, i64)> = raw_toks.iter().filter(|t| t.form.is_some()).filter_map(|t| parse_cite(&t.cite)).collect();
        let Some(first) = cites.first().cloned() else { continue };
        let Some(&book) = book_idx.get(first.0.as_str()) else { continue };
        let same: Vec<i64> = cites.iter().filter(|c| c.0 == first.0 && c.1 == first.1).map(|c| c.2).collect();
        let v0 = *same.iter().min().unwrap();
        let v1 = *same.iter().max().unwrap();

        let id_to_idx: HashMap<i64, usize> = raw_toks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        let parse: Vec<ParseTok> = raw_toks
            .iter()
            .map(|t| ParseTok {
                lemma: t.lemma.clone(),
                pos: t.pos.clone(),
                morph: t.morph.clone(),
                head: t.head_id.and_then(|h| id_to_idx.get(&h).copied()),
                relation: t.relation.clone(),
                empty: t.form.is_none(),
            })
            .collect();
        let found = skills::detect(&parse);

        let real_toks: Vec<&RawTok> = raw_toks.iter().filter(|t| t.form.is_some()).collect();
        // Skip fragments with no verb and lists of names (genealogies, transliterated Aramaic).
        if !real_toks.iter().any(|t| t.pos == "V-") {
            continue;
        }
        let names = real_toks.iter().filter(|t| t.pos == "Ne" || t.pos == "F-").count();
        if names * 2 > real_toks.len() {
            continue;
        }
        // The treebank has no punctuation. A token with nothing after it is joined to the
        // next only when the next is an enclitic (ne|que, semet|ipsum); otherwise a space is restored.
        let mut text = String::new();
        let mut glue: Vec<bool> = Vec::new();
        for (k, t) in real_toks.iter().enumerate() {
            text.push_str(t.form.as_deref().unwrap_or(""));
            if let Some(next) = real_toks.get(k + 1) {
                let nf = next.form.as_deref().unwrap_or("");
                let glued = t.after.is_empty() && matches!(nf, "que" | "c" | "ne" | "ve" | "met" | "ipsum" | "ipso" | "ipsos" | "ipsis" | "ipsa" | "ipsam" | "ipsi");
                if !glued {
                    text.push(' ');
                }
                glue.push(glued);
            } else {
                glue.push(true);
            }
        }
        // Raw difficulty: length, vocabulary rarity and constructions.
        let len_s = ((real as f64 - 3.0) / 27.0).clamp(0.0, 1.0) * 30.0;
        let mut rar: Vec<f64> = raw_toks
            .iter()
            .filter(|t| t.form.is_some() && is_content(&t.pos))
            .map(|t| ((*rank.get(&t.lemma).unwrap_or(&3000) as f64).log2() / 11.0).clamp(0.0, 1.0))
            .collect();
        rar.sort_by(|a, b| b.partial_cmp(a).unwrap());
        let mean = if rar.is_empty() { 0.0 } else { rar.iter().sum::<f64>() / rar.len() as f64 };
        let top: f64 = if rar.is_empty() { 0.0 } else { rar.iter().take(3).sum::<f64>() / rar.len().min(3) as f64 };
        let vocab_s = (0.5 * mean + 0.5 * top) * 35.0;
        let w: f64 = found.iter().filter_map(|id| skills::skill(id)).map(|s| s.weight as f64).sum();
        let syn_s = (w / 16.0).clamp(0.0, 1.0) * 35.0;

        sents.push(Sent { book, chapter: first.1, v0, v1, text, glue, toks: raw_toks, parse, skills: found, raw_difficulty: len_s + vocab_s + syn_s });
    }
    if sents.is_empty() {
        bail!("no sentences parsed from the treebank");
    }

    // Difficulty becomes a percentile, so "level 40" means "handles the easiest 40% of sentences".
    let mut order: Vec<usize> = (0..sents.len()).collect();
    order.sort_by(|&a, &b| sents[a].raw_difficulty.partial_cmp(&sents[b].raw_difficulty).unwrap());
    let mut pct = vec![0.0f64; sents.len()];
    for (pos, &i) in order.iter().enumerate() {
        pct[i] = 100.0 * pos as f64 / (sents.len() - 1).max(1) as f64;
    }

    eprintln!("Writing {}", paths::corpus_db().display());
    let tmp = paths::data_dir().join("corpus.db.part");
    let _ = std::fs::remove_file(&tmp);
    let mut db = Connection::open(&tmp)?;
    db.execute_batch(
        "PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF;
         CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT);
         CREATE TABLE books(id INTEGER PRIMARY KEY, code TEXT, name TEXT, chapters INTEGER, sentences INTEGER);
         CREATE TABLE sentences(id INTEGER PRIMARY KEY, book_id INTEGER, chapter INTEGER, verse_start INTEGER, verse_end INTEGER,
            citation TEXT, text TEXT, reference TEXT, n_tokens INTEGER, difficulty REAL);
         CREATE TABLE tokens(sentence_id INTEGER, idx INTEGER, form TEXT, lemma TEXT, pos TEXT, morph TEXT, head_idx INTEGER,
            relation TEXT, after TEXT, PRIMARY KEY(sentence_id, idx)) WITHOUT ROWID;
         CREATE TABLE lemmas(lemma TEXT PRIMARY KEY, pos TEXT, freq INTEGER, rank INTEGER, gloss TEXT, long TEXT);
         CREATE TABLE sentence_skills(sentence_id INTEGER, skill TEXT, PRIMARY KEY(sentence_id, skill)) WITHOUT ROWID;",
    )?;
    let tx = db.transaction()?;
    {
        tx.execute("INSERT INTO meta VALUES('built', ?1)", params![paths::now().to_string()])?;
        tx.execute(
            "INSERT INTO meta VALUES('sources', 'Latin text and annotation: PROIEL Treebank, Jerome''s Vulgate (CC BY-NC-SA 4.0). English: Douay-Rheims, Challoner revision (public domain). Glosses: Collatinus (GPL).')",
            [],
        )?;
        let mut ins_s = tx.prepare("INSERT INTO sentences VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)")?;
        let mut ins_t = tx.prepare("INSERT INTO tokens VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)")?;
        let mut ins_k = tx.prepare("INSERT INTO sentence_skills VALUES(?1,?2)")?;
        let mut per_book: HashMap<usize, (i64, i64)> = HashMap::new();
        let mut missing_ref = 0;
        for (i, s) in sents.iter().enumerate() {
            let id = i as i64 + 1;
            let b = BOOKS[s.book];
            let citation = if s.v0 == s.v1 { format!("{} {}:{}", b.1, s.chapter, s.v0) } else { format!("{} {}:{}-{}", b.1, s.chapter, s.v0, s.v1) };
            let reference: Vec<String> = (s.v0..=s.v1).filter_map(|v| douay.get(&(b.2.to_string(), s.chapter, v)).cloned()).collect();
            if reference.is_empty() {
                missing_ref += 1;
            }
            let real = s.toks.iter().filter(|t| t.form.is_some()).count() as i64;
            ins_s.execute(params![id, s.book as i64 + 1, s.chapter, s.v0, s.v1, citation, s.text, reference.join(" "), real, pct[i]])?;
            // Map full-list indices (with empty tokens) to real-token indices.
            let mut real_idx: Vec<Option<i64>> = Vec::with_capacity(s.toks.len());
            let mut n = 0;
            for t in &s.toks {
                if t.form.is_some() {
                    real_idx.push(Some(n));
                    n += 1;
                } else {
                    real_idx.push(None);
                }
            }
            for (j, t) in s.toks.iter().enumerate() {
                let Some(form) = &t.form else { continue };
                let head = s.parse[j].head.and_then(|h| real_idx[h]);
                let after = if s.glue[real_idx[j].unwrap() as usize] { "" } else { " " };
                ins_t.execute(params![id, real_idx[j], form, t.lemma, t.pos, t.morph, head, t.relation, after])?;
            }
            for k in &s.skills {
                ins_k.execute(params![id, k])?;
            }
            let e = per_book.entry(s.book).or_insert((0, 0));
            e.0 = e.0.max(s.chapter);
            e.1 += 1;
        }
        for (i, b) in BOOKS.iter().enumerate() {
            let (ch, n) = per_book.get(&i).copied().unwrap_or((0, 0));
            tx.execute("INSERT INTO books VALUES(?1,?2,?3,?4,?5)", params![i as i64 + 1, b.0, b.1, ch, n])?;
        }
        let mut ins_l = tx.prepare("INSERT INTO lemmas VALUES(?1,?2,?3,?4,?5,?6)")?;
        let (mut unglossed, mut marked) = (0, 0);
        for (lemma, (f, pos)) in &freq {
            let g = gloss_for(&glosses, lemma, pos);
            if g.is_empty() {
                unglossed += 1;
            }
            let long = macron_for(&macrons, lemma, pos);
            if !long.is_empty() {
                marked += 1;
            }
            ins_l.execute(params![lemma, pos, f, rank[lemma], g, long])?;
        }
        eprintln!(
            "  {} sentences, {} lemmas ({} without a gloss, {} with long vowels marked), {} sentences without an English reference",
            sents.len(),
            freq.len(),
            unglossed,
            marked,
            missing_ref
        );
    }
    tx.commit()?;
    db.execute_batch(
        "CREATE INDEX tokens_lemma ON tokens(lemma);
         CREATE INDEX skills_skill ON sentence_skills(skill);
         CREATE INDEX sent_book ON sentences(book_id, chapter, verse_start);
         CREATE INDEX sent_diff ON sentences(difficulty);",
    )?;
    drop(db);
    std::fs::rename(tmp, paths::corpus_db())?;
    eprintln!("Done.");
    Ok(())
}
