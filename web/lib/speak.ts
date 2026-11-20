/**
 * Reading Latin aloud with the voices the device already has. Almost none has a Latin
 * voice, so an Italian one is used: it reads Latin the way the Church does (c and g soft
 * before e and i, ae as e), which is the pronunciation that suits the Vulgate.
 */

/** The voice to read Latin with, or null when the device has none that will do. */
export function latinVoice(voices: SpeechSynthesisVoice[]): SpeechSynthesisVoice | null {
  const of = (prefix: string) => voices.filter((v) => v.lang.toLowerCase().replace("_", "-").startsWith(prefix));
  // A voice that lives on the device speaks at once and works offline.
  const best = (list: SpeechSynthesisVoice[]) => list.find((v) => v.localService) ?? list[0] ?? null;
  return best(of("la")) ?? best(of("it")) ?? best(of("es")) ?? null;
}

/** True when this browser can speak at all. */
export function canSpeak(): boolean {
  return typeof window !== "undefined" && "speechSynthesis" in window && typeof SpeechSynthesisUtterance !== "undefined";
}

/**
 * What to hand the voice for a sentence: the spellings an Italian voice would trip on are
 * respelt (ph as f, final -ti- before a vowel as -zi-, y as i), and nothing else changes.
 */
export function spoken(text: string): string {
  return text
    .toLowerCase()
    .replace(/ph/g, "f")
    .replace(/th/g, "t")
    .replace(/y/g, "i")
    .replace(/([^stx])ti(?=[aeou])/g, "$1zi")
    .replace(/ae|oe/g, "e");
}

/** Say a sentence. Whatever was being said is cut off. `onEnd` runs when it finishes or fails. */
export function speak(text: string, onEnd?: () => void): boolean {
  if (!canSpeak()) return false;
  const synth = window.speechSynthesis;
  const voice = latinVoice(synth.getVoices());
  if (!voice) return false;
  synth.cancel();
  const u = new SpeechSynthesisUtterance(spoken(text));
  u.voice = voice;
  u.lang = voice.lang;
  // A little slower than speech: this is for following the words, not for conversation.
  u.rate = 0.82;
  if (onEnd) {
    u.onend = onEnd;
    u.onerror = onEnd;
  }
  synth.speak(u);
  return true;
}

export function stopSpeaking() {
  if (canSpeak()) window.speechSynthesis.cancel();
}
