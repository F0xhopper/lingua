//! Punctuation for the Vulgate text, which the treebank gives without any.
//!
//! The marks are worked out from the syntax the treebank records, and only where that syntax
//! leaves little doubt: commas round a person addressed and round subordinate and relative
//! clauses, a question mark after a direct question, a colon where speech is about to be
//! quoted, and otherwise a full stop. A clause that is interrupted by other words is left
//! alone. The text itself is never changed: the marks travel beside the words and the
//! reader can turn them off.

/// One word of a sentence, as far as punctuation needs to know it.
pub struct Tok<'a> {
    pub lemma: &'a str,
    pub pos: &'a str,
    pub morph: &'a str,
    pub relation: &'a str,
    /// Index of the word this one depends on, if any.
    pub head: Option<usize>,
}

impl Tok<'_> {
    fn finite(&self) -> bool {
        self.pos == "V-" && matches!(self.morph.chars().nth(3), Some('i') | Some('s') | Some('m'))
    }
}

/// Verbs that introduce quoted speech.
const SAY: &[&str] = &["dico", "aio", "respondeo", "inquam", "clamo", "exclamo"];
/// Words that open a direct question whatever their part of speech is tagged as.
const ASK: &[&str] = &["numquid", "nonne", "num", "utrum", "quare", "quomodo", "cur", "quid"];

/// The words from `lo` to `hi` that hang, directly or not, from word `i`: `None` when they
/// are not an unbroken run.
fn span(toks: &[Tok], i: usize) -> Option<(usize, usize)> {
    let mut inside = vec![false; toks.len()];
    inside[i] = true;
    // A word belongs to the clause when the chain of heads above it reaches `i`.
    for (j, slot) in inside.iter_mut().enumerate() {
        let (mut cur, mut hops) = (toks[j].head, 0);
        while let Some(h) = cur {
            if h == i {
                *slot = true;
                break;
            }
            hops += 1;
            if h >= toks.len() || hops > toks.len() {
                break;
            }
            cur = toks[h].head;
        }
    }
    let lo = inside.iter().position(|x| *x)?;
    let hi = inside.iter().rposition(|x| *x)?;
    inside[lo..=hi].iter().all(|x| *x).then_some((lo, hi))
}

/// True when word `i` stands in the main clause: the first finite verb above it is the
/// sentence's own predicate, or one of several joined by "and".
fn in_main_clause(toks: &[Tok], i: usize) -> bool {
    let (mut cur, mut hops) = (Some(i), 0);
    while let Some(c) = cur {
        let t = &toks[c];
        if t.finite() || t.head.is_none() {
            let top = |k: usize| toks[k].head.is_none();
            let under_and = t.head.map(|h| h < toks.len() && toks[h].pos == "C-" && top(h)).unwrap_or(false);
            return matches!(t.relation, "pred" | "parpred") && (top(c) || under_and);
        }
        hops += 1;
        if hops > toks.len() {
            return false;
        }
        cur = t.head.filter(|h| *h < toks.len());
    }
    false
}

/// The mark that follows each word ("" for none). `reference` is the English of the verse,
/// used only to confirm what the syntax already suggests.
pub fn punctuate(toks: &[Tok], reference: &str) -> Vec<String> {
    let n = toks.len();
    let mut after = vec![String::new(); n];
    if n == 0 {
        return after;
    }
    // A comma each side of a run of words, except at the ends of the sentence.
    let set_off = |after: &mut Vec<String>, lo: usize, hi: usize| {
        // Not straight after the "and" or "but" that leads into the clause: "et si quis...".
        if lo > 0 && toks[lo - 1].pos != "C-" {
            after[lo - 1] = ",".into();
        }
        if hi + 1 < n {
            after[hi] = ",".into();
        }
    };
    for (i, t) in toks.iter().enumerate() {
        // Someone addressed: "Domine, salva nos".
        let addressed = t.relation == "voc" && t.pos != "V-" && t.pos != "I-";
        // A clause of purpose, cause, condition or time, opened by its conjunction.
        let adverbial = t.pos == "G-" && t.relation == "adv";
        if addressed || adverbial {
            if let Some((lo, hi)) = span(toks, i) {
                if !adverbial || lo == i {
                    set_off(&mut after, lo, hi);
                }
            }
            continue;
        }
        // A relative clause: its verb hangs from the word it describes (or stands as the
        // subject), and the clause opens with the relative, alone or after a preposition.
        if t.finite() && matches!(t.relation, "atr" | "apos" | "sub") {
            if let Some((lo, hi)) = span(toks, i) {
                let relative = |k: usize| k <= hi && matches!(toks[k].pos, "Pr" | "Dq");
                if relative(lo) || (toks[lo].pos == "R-" && relative(lo + 1)) {
                    set_off(&mut after, lo, hi);
                }
            }
        }
    }

    // The end of the sentence.
    let question = toks.iter().enumerate().any(|(i, t)| (matches!(t.pos, "Pi" | "Du") || ASK.contains(&t.lemma)) && t.pos != "Px" && in_main_clause(toks, i));
    let quoting = !question && reference.contains(':') && {
        // A verb of saying with nothing said yet: either the last main verb of the sentence,
        // or a "saying" that closes it (et clamabant dicentes).
        toks.iter().enumerate().any(|(v, t)| {
            let says = t.pos == "V-" && SAY.contains(&t.lemma) && !toks.iter().any(|d| d.head == Some(v) && matches!(d.relation, "comp" | "obj" | "xobj"));
            let last_main = || toks.iter().enumerate().rev().find(|(i, t)| t.finite() && in_main_clause(toks, *i)).map(|(i, _)| i) == Some(v);
            let closes = || span(toks, v).map(|(_, hi)| hi == n - 1).unwrap_or(false);
            says && (last_main() || (!t.finite() && closes()))
        })
    };
    after[n - 1] = if question { "?" } else if quoting { ":" } else { "." }.into();
    after
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "form/pos/relation>head" for each word, as the corpus stores them. The morphology is
    /// only needed to tell a finite verb, so every verb here is given as one.
    fn marks(spec: &'static str, reference: &str) -> String {
        let parts: Vec<Vec<&str>> = spec.split(' ').map(|w| w.split(['/', '>']).collect()).collect();
        // The one lemma these tests turn on: the verb of saying.
        let lemma = |form: &'static str| if form == "dixit" { "dico" } else { form };
        let toks: Vec<Tok> = parts
            .iter()
            .map(|p| Tok { lemma: lemma(p[0]), pos: p[1], morph: if p[1] == "V-" { "3spia----i" } else { "----------" }, relation: p[2], head: p[3].parse().ok() })
            .collect();
        let after = punctuate(&toks, reference);
        parts.iter().zip(after).map(|(p, a)| format!("{}{a}", p[0])).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn purpose_clauses_are_set_off_and_the_sentence_ends_with_a_stop() {
        let got = marks(
            "hic/Pd/sub>1 venit/V-/pred>R in/R-/adv>1 testimonium/Nb/obl>2 ut/G-/adv>1 testimonium/Nb/obj>6 perhiberet/V-/pred>4 de/R-/narg>5 lumine/Nb/obl>7 ut/G-/adv>6 omnes/Px/sub>11 crederent/V-/pred>9 per/R-/adv>11 illum/Pd/obl>12",
            "",
        );
        assert_eq!(got, "hic venit in testimonium, ut testimonium perhiberet de lumine, ut omnes crederent per illum.");
    }

    #[test]
    fn a_person_addressed_and_a_condition_each_get_their_commas() {
        let got = marks("Domine/Nb/voc>R si/G-/adv>8 fuisses/V-/pred>1 hic/Df/xobj>2 frater/Nb/sub>8 meus/Ps/atr>4 non/Df/aux>8 fuisset/V-/aux>8 mortuus/V-/pred>R", "");
        assert_eq!(got, "Domine, si fuisses hic, frater meus non fuisset mortuus.");
    }

    #[test]
    fn a_relative_clause_is_set_off_but_a_that_clause_is_not() {
        let rel = marks("erat/V-/pred>R lux/Nb/sub>0 vera/A-/atr>1 quae/Pr/sub>4 inluminat/V-/apos>1 omnem/Px/atr>6 hominem/Nb/obj>4", "");
        assert_eq!(rel, "erat lux vera, quae inluminat omnem hominem.");
        let that = marks("rabbi/Nb/voc>R scimus/V-/pred>R quia/G-/comp>1 a/R-/obl>5 Deo/Nb/obl>3 venisti/V-/pred>2", "");
        assert_eq!(that, "rabbi, scimus quia a Deo venisti.");
    }

    #[test]
    fn a_direct_question_ends_with_a_question_mark_and_an_indirect_one_does_not() {
        assert_eq!(marks("quid/Pi/obj>1 quaeritis/V-/pred>R", ""), "quid quaeritis?");
        let indirect = marks("nesciebant/V-/pred>R quid/Pi/obj>2 diceret/V-/comp>0", "");
        assert_eq!(indirect, "nesciebant quid diceret.");
    }

    #[test]
    fn a_verb_of_saying_with_nothing_said_yet_ends_with_a_colon() {
        let spec = "dixit/V-/pred>R ergo/Df/aux>0 Martha/Ne/sub>0 ad/R-/obl>0 Iesum/Ne/obl>3";
        assert_eq!(marks(spec, "Martha therefore said to Jesus: Lord"), "dixit ergo Martha ad Iesum:");
        // Without the English to confirm it, the cautious choice is a full stop.
        assert_eq!(marks(spec, ""), "dixit ergo Martha ad Iesum.");
        // What was said is in the sentence: no colon.
        assert_eq!(marks("dixit/V-/pred>R haec/Pd/obj>0", "He said: these things"), "dixit haec.");
        // A clause that follows "and" or "but" is not cut off from it.
        let after_and = marks("et/C-/aux>4 si/G-/adv>4 venerit/V-/pred>1 Petrus/Ne/sub>2 gaudebo/V-/pred>R", "");
        assert_eq!(after_and, "et si venerit Petrus, gaudebo.");
    }

    #[test]
    fn a_clause_broken_up_by_other_words_is_left_alone() {
        // The relative clause's words (1 and 3) are separated by one that is not part of it.
        let got = marks("vir/Nb/sub>4 qui/Pr/sub>3 hodie/Df/adv>4 venit/V-/atr>0 dixit/V-/pred>R", "");
        assert_eq!(got, "vir qui hodie venit dixit.");
    }
}
