import { expect, test, type Page } from "@playwright/test";

/** The words of the sentence itself, not the grey text that stands around it. */
const MAIN = 'p.latin .word:not([data-around="true"])';

/**
 * Start each test as a brand-new learner. The explanation of a construction on first
 * meeting is turned off unless a test asks for it, so that a session's steps are the same
 * whichever sentences it draws.
 */
async function fresh(page: Page, settings: Record<string, unknown> = {}) {
  const erased = await page.request.post("/api/account/erase", { data: {} });
  expect(erased.ok()).toBe(true);
  const saved = await page.request.post("/api/settings", { data: { explain_new: false, ...settings } });
  expect(saved.ok()).toBe(true);
}

const placed = { level: 20, practice_goal: 5 };

/** Start the day's translation practice. (The main button on Today starts the reading.) */
async function practise(page: Page) {
  const started = await page.request.post("/api/action", { data: { type: "practise" } });
  expect(started.ok()).toBe(true);
  await page.goto("/session");
}
const phone = (page: Page) => (page.viewportSize()?.width ?? 1000) < 860;

/** Open a page that lives in the sidebar on a desktop and in the tab bar or More sheet on a phone. */
async function open(page: Page, label: string) {
  if (!phone(page)) return page.locator("aside").getByRole("link", { name: label }).click();
  const tab = page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: label });
  if (await tab.count()) return tab.click();
  await page.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("link", { name: label }).last().click();
}

let errors: string[] = [];
test.beforeEach(({ page }) => {
  errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    if (m.type() === "error") errors.push(m.text());
  });
});
test.afterEach(() => {
  expect(errors, "no errors in the browser console").toEqual([]);
});

test("a new learner starts at Gradus II, then does a typed sentence from look-up to feedback", async ({ page }) => {
  await fresh(page, { practice_goal: 5 });
  await page.goto("/");

  // Nobody has to choose a level: a new learner starts at the bottom of Gradus II, with the plan ready,
  // and is asked once whether they have Latin already.
  await expect(page.getByText("Have you read Latin before?")).toBeVisible();
  await expect(page.getByRole("list").getByText("Read 2 passages in John")).toBeVisible();
  await expect(page.getByRole("list").getByText("Translate 5 sentences")).toBeVisible();
  // The level is one band and a bar: what is behind it is on the Progress page.
  await expect(page.getByRole("link", { name: /^Level: Gradus II, Beginner/ })).toBeVisible();
  await expect(page.getByText("Beginner", { exact: true })).toBeVisible();
  // What has been read is counted in words, from the first day.
  await expect(page.getByText("Words read")).toBeVisible();
  await expect(page.getByText("0 sentences in the past year")).toBeVisible();
  await practise(page);

  await expect(page).toHaveURL(/\/session$/);
  const words = page.locator(MAIN);
  await expect(words.first()).toBeVisible();
  await expect(page.getByText("1 / 5")).toBeVisible();
  // The first time, how a sentence works is explained; once read, it is not shown again.
  await expect(page.getByRole("heading", { name: "How a sentence works" })).toBeVisible();
  await page.getByRole("button", { name: "Got it" }).click();
  await expect(page.getByRole("heading", { name: "How a sentence works" })).toHaveCount(0);

  // The text around the sentence runs on with it in grey, and its words open freely.
  const grey = page.locator('p.latin .word[data-around="true"]');
  if ((await grey.count()) > 0) {
    await expect(page.getByText("Translate the part in dark ink")).toHaveCount(0);
    await expect(page.getByText("Before it, in English")).toHaveCount(0);
    await grey.first().click();
    await expect(page.getByText("Not part of what you translate")).toBeVisible();
    await expect(page.getByRole("button", { name: "Look up" })).toHaveCount(0);
    await grey.first().click();
    await expect(page.getByText("Not part of what you translate")).toHaveCount(0);
  }

  // Nothing is given away until asked for.
  await expect(page.getByText("Douay-Rheims")).toHaveCount(0);
  // Every word is closed until asked for, and no meanings come with the sentence.
  await expect(page.getByLabel("New words in this sentence")).toHaveCount(0);
  const closed = page.locator(MAIN);
  // Looking a word up gives its meaning and its form together.
  await closed.first().click();
  await page.getByRole("button", { name: "Look up" }).click();
  await expect(page.locator(".inset").getByText("—")).toBeVisible();
  await expect(closed.first()).toHaveAttribute("data-glossed", "true");
  await expect(page.getByRole("button", { name: "Look up" })).toHaveCount(0);
  if ((await closed.count()) > 1) {
    await closed.nth(1).click();
    await page.getByRole("button", { name: "Not sure" }).click();
    await expect(closed.nth(1)).toHaveAttribute("data-unsure", "true");
  }
  // A quicker way with a mouse: holding Alt and pointing at a word looks it up, and its
  // meaning then shows whenever it is pointed at.
  if (!phone(page) && (await closed.count()) > 2) {
    await closed.nth(1).click();
    await closed.nth(2).hover();
    await expect(page.getByRole("tooltip")).toHaveCount(0);
    await page.keyboard.down("Alt");
    await expect(closed.nth(2)).toHaveAttribute("data-glossed", "true");
    await page.keyboard.up("Alt");
    await expect(closed.nth(2).getByRole("tooltip")).toContainText("—");
    await page.mouse.move(0, 0);
    await expect(page.getByRole("tooltip")).toHaveCount(0);
  }

  // The answer is checked by the tutor: there is nothing to rate oneself.
  await page.getByLabel("Your translation").fill("my attempt at it");
  await page.getByLabel("Your translation").press("Enter");
  await expect(page.getByText("A canned grade.")).toBeVisible();
  await expect(page.getByText("Understood")).toBeVisible();
  await expect(page.getByText("my attempt at it")).toBeVisible();
  await expect(page.getByRole("button", { name: /Fully|Mostly|Lost/ })).toHaveCount(0);
  await page.getByRole("button", { name: "Every word" }).click();
  await expect(page.getByRole("button", { name: "Hide the words" })).toBeVisible();

  // Trying again is offered and marked as not counted.
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByText("Second try · not counted")).toBeVisible();
  await page.getByLabel("Your translation").fill("again");
  await page.getByRole("button", { name: "Check" }).click();
  await page.getByRole("button", { name: /Continue|Correct it/ }).click();

  // Either a quick check or the next sentence; finish early from wherever that is.
  await page.getByRole("button", { name: "End", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Session complete" })).toBeVisible();
  await expect(page.getByText("Stored for review")).toBeVisible();
  await expect(page.getByText("Next in today’s plan")).toBeVisible();
  await page.getByRole("link", { name: "Back to today" }).click();
  await expect(page.getByRole("list").getByText("1 of 5 done today")).toBeVisible();
  // The second try is activity too, though it does not count towards the goal.
  await expect(page.getByText("2 sentences in the past year")).toBeVisible();

  // The words that were looked up or marked are on the Words page, due tomorrow.
  await open(page, "Words");
  await expect(page.getByRole("heading", { name: "Words" })).toBeVisible();
  const rows = page.locator(".row", { hasText: "tomorrow" });
  await expect(rows.first()).toBeVisible();
  const before = await rows.count();
  await rows.first().getByRole("button", { name: "I know it" }).click();
  await expect(rows).toHaveCount(before - 1);
});

test("a session: each answer is checked, a miss is corrected, through to the summary", async ({ page }) => {
  await fresh(page, { ...placed, practice_goal: 3 });
  await practise(page);
  const box = page.getByLabel("Your translation");
  for (let i = 0; i < 3; i++) {
    await expect(box).toBeVisible();
    // The stand-in for the model gives the score written in the answer.
    await box.fill(i === 0 ? "a poor attempt 40" : "a good attempt 95");
    await box.press("Enter");
    await expect(page.getByText("A canned grade.")).toBeVisible();
    if (i === 0) {
      // A miss names the Latin that went wrong, and that part is translated once more.
      await expect(page.getByText("Partly understood")).toBeVisible();
      await page.getByRole("button", { name: "Correct it" }).click();
      await expect(page.getByText("Translate just this part again:")).toBeVisible();
      await page.getByLabel("Your correction").fill("the right words");
      await page.getByLabel("Your correction").press("Enter");
      await expect(page.getByText("That is it.")).toBeVisible();
    }
    await page.getByRole("button", { name: "Continue" }).click();
    // A quick check may follow a good answer, but never after the last sentence.
    const check = page.getByText("A quick check");
    const done = page.getByRole("heading", { name: "Session complete" });
    await expect(check.or(box).or(done).first()).toBeVisible();
    if (await check.isVisible()) {
      expect(i).toBeLessThan(2);
      await page.locator(".card-body .grid button").first().click();
      await page.getByRole("button", { name: "Continue" }).click();
    }
  }
  await expect(page.getByRole("heading", { name: "Session complete" })).toBeVisible();
  await expect(page.getByText(/^3 sentences, \d+% on average\.$/)).toBeVisible();
});

test("reading: look a word up, mark what was not followed, and translate only that", async ({ page }) => {
  await fresh(page, placed);
  await page.goto("/read");
  await expect(page.getByRole("heading", { name: "Read" })).toBeVisible();
  const mark = page.locator(".row", { hasText: "Mark" }).first();
  await mark.getByRole("button", { name: "Begin" }).click();
  await expect(page).toHaveURL(/\/session$/);
  await expect(page.getByRole("heading", { name: /^Mark, from Mark/ })).toBeVisible();
  const sentences = page.locator("p.latin-sm");
  await expect(sentences).toHaveCount(4);

  // Looking a word up stores it.
  const closed = page.locator("p.latin-sm .word");
  await closed.nth(0).click();
  await expect(page.getByText(/stored so far/)).toHaveCount(0);
  await page.getByRole("button", { name: "Look up" }).click();
  await expect(page.getByRole("button", { name: "Look up" })).toHaveCount(0);
  await expect(page.getByText("1 word stored so far.")).toBeVisible();

  await page.getByRole("button", { name: "I have read it" }).click();
  await page.getByRole("button", { name: /Sentence 2:/ }).click();
  await expect(page.getByText("1 sentence marked.")).toBeVisible();
  await page.getByRole("button", { name: "Translate those" }).click();
  await expect(page.getByText("From the passage: 2 to translate, one as a check")).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();

  // It ends with the passage once more: the English is there to be shown, and every word opens.
  await expect(page.getByText("Once more, to finish")).toBeVisible();
  await expect(sentences).toHaveCount(4);
  // The English is there with nothing to switch on: a verse's once, under the last of its sentences.
  await expect(page.locator(".leaf p.text-muted").first()).toBeVisible();
  const english = await page.locator(".leaf p.text-muted").allInnerTexts();
  expect(new Set(english).size).toBe(english.length);
  await expect(page.getByLabel("Show the English under each sentence")).toHaveCount(0);
  await sentences.nth(2).locator(".word").first().click();
  await expect(page.locator(".inset").getByText("—")).toBeVisible();
  await expect(page.getByRole("button", { name: "Look up" })).toHaveCount(0);
  await page.getByRole("button", { name: "Done" }).click();
  // It ends by saying what the reading came to: the words read, and what was looked up.
  await expect(page.getByRole("heading", { name: "Passage read" })).toBeVisible();
  await expect(page.getByText(/words of Latin read, 1 word looked up\./)).toBeVisible();
  await expect(page.getByText("Look-ups per 100 words")).toBeVisible();
  await expect(page.getByText("Your first passage")).toBeVisible();
  await page.getByRole("button", { name: "Back to today" }).click();
  await expect(page).toHaveURL(/\/$/);

  // The place is kept and the book is now the one being read.
  await open(page, "Read");
  await expect(mark.getByText("Reading", { exact: true })).toBeVisible();
  await expect(mark.getByText(/After Mark/)).toBeVisible();
  await expect(mark.getByRole("button", { name: "Read on", exact: true })).toBeVisible();
  await mark.getByRole("button", { name: "Start again" }).click();
  await mark.getByRole("button", { name: "Yes, start again" }).click();
  await expect(mark.getByRole("button", { name: "Begin" })).toBeVisible();
});

test("drills: a card first, then which-is-it before translating; focus and word drills", async ({ page }) => {
  await fresh(page, placed);
  // The old address still arrives: drilling is a section of Practise now.
  await page.goto("/drill");
  await expect(page).toHaveURL(/\/practise/);
  await expect(page.getByRole("heading", { name: "Practise", level: 1 })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Drill one thing" })).toBeVisible();
  await page.getByRole("button", { name: /Perfect or imperfect\?/ }).click();
  await expect(page.getByText("Before you begin")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Perfect or imperfect?" })).toBeVisible();
  await page.getByRole("button", { name: "Begin" }).click();
  await expect(page.getByText("Before you translate: which of these is in this sentence?")).toBeVisible();
  await page.getByRole("button", { name: "Perfect", exact: true }).click();
  await expect(page.getByText(/Right: |Not this time: /)).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();

  // Focus and avoid are preferences, kept with the settings and apart from what starts a session.
  await open(page, "Practise");
  await expect(page.getByRole("button", { name: "Focus on Dative" })).toHaveCount(0);
  await page.getByRole("link", { name: "Choose what it leans towards" }).click();
  await expect(page).toHaveURL(/\/settings#focus$/);
  await expect(page.getByText("What practice leans towards")).toBeVisible();
  const dative = page.locator("div").filter({ has: page.getByRole("button", { name: "Focus on Dative" }) }).last();
  await dative.getByRole("button", { name: "Focus on Dative" }).click();
  await expect(dative.getByRole("button", { name: "Focus on Dative" })).toHaveAttribute("aria-pressed", "true");
  await dative.getByRole("button", { name: "Avoid Dative" }).click();
  await expect(dative.getByRole("button", { name: "Focus on Dative" })).toHaveAttribute("aria-pressed", "false");
  await page.getByRole("button", { name: "Clear focus and avoid" }).click();
  await expect(dative.getByRole("button", { name: "Avoid Dative" })).toHaveAttribute("aria-pressed", "false");

  // Drilling a word is done from the Words page.
  await open(page, "Words");
  await page.getByLabel("Word to drill").fill("discipulus");
  await page.getByLabel("Word to drill").press("Enter");
  await expect(page.getByText("Word drill: discipulus")).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();

  // A word that is not in the corpus is reported, not silently ignored.
  await open(page, "Words");
  await page.getByLabel("Word to drill").fill("zzzz");
  await page.getByLabel("Word to drill").press("Enter");
  await expect(page.getByText('No sentences with "zzzz" in the current sources.')).toBeVisible();
});

test("the forms warm-up, progress and settings", async ({ page }) => {
  await fresh(page, placed);
  await page.goto("/practise");
  await page.getByRole("button", { name: /Forms warm-up/ }).click();
  for (let i = 0; i < 8; i++) {
    await expect(page.getByText("A quick check")).toBeVisible();
    await page.locator(".card-body .grid button").first().click();
    await page.getByRole("button", { name: "Continue" }).click();
  }
  await expect(page.getByRole("heading", { name: "Session complete" })).toBeVisible();
  await expect(page.getByText(/of 8 forms right\./)).toBeVisible();
  await page.getByRole("link", { name: "Back to today" }).click();

  await open(page, "Progress");
  await expect(page.getByRole("heading", { name: "Progress" })).toBeVisible();
  await expect(page.getByText(/^Gradus II · Beginner/).first()).toBeVisible();
  // What the next step asks for is a short list, each thing ticked once it is there.
  await expect(page.getByText("What Gradus III asks for")).toBeVisible();
  await expect(page.getByText(/0 of 3 passages read with their questions/)).toBeVisible();
  // How it is worked out is there for anyone who wants it, and says what each kind of work counts for.
  await expect(page.getByText("What moves your level")).toBeHidden();
  await page.getByText("How your level is worked out").click();
  await expect(page.getByText("What moves your level")).toBeVisible();
  await expect(page.getByText("A passage with its questions")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Skills" })).toBeVisible();

  await open(page, "Settings");
  await page.getByRole("radiogroup", { name: "Sentences to translate each day" }).getByRole("radio", { name: "15" }).click();
  await page.getByRole("button", { name: "Luke" }).click();
  await expect(page.getByText("Practice and drills draw from: Luke.")).toBeVisible();
  await page.reload();
  await expect(page.getByRole("radiogroup", { name: "Sentences to translate each day" }).getByRole("radio", { name: "15" })).toHaveAttribute("aria-checked", "true");
  await expect(page.getByRole("button", { name: "Luke" })).toHaveAttribute("aria-pressed", "true");

  // Practice now comes only from Luke, and the new session length is in force.
  await open(page, "Today");
  await expect(page.getByRole("list").getByText("Translate 15 sentences")).toBeVisible();
  await practise(page);
  await expect(page.getByText(/Luke \d+:\d+/)).toBeVisible();
  await expect(page.getByLabel("Your translation")).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();

  // Starting again asks first, then goes back to Gradus II and keeps the history.
  await open(page, "Settings");
  await page.getByRole("button", { name: "Start again…" }).click();
  await page.getByRole("button", { name: "Yes, start again" }).click();
  await expect(page.getByText("Your level is back at the start of Gradus II.")).toBeVisible();

  // Erasing needs the word typed out, and clears everything.
  await open(page, "Settings");
  await page.getByRole("button", { name: "Erase…" }).click();
  await expect(page.getByRole("button", { name: "Erase", exact: true })).toBeDisabled();
  await page.getByLabel("Type ERASE to confirm").fill("ERASE");
  await page.getByRole("button", { name: "Erase", exact: true }).click();
  await expect(page.getByText("0 sentences in the past year")).toBeVisible();
  await expect(page.getByRole("list").getByText("Translate 5 sentences")).toBeVisible();
});

test("a session left half-way is offered again and resumes where it was", async ({ page }) => {
  await fresh(page, placed);
  await practise(page);
  const latin = page.locator("p.latin");
  await expect(latin).toBeVisible();
  // The text itself, not as displayed: the first letter is shown as a capital.
  const sentence = ((await latin.textContent()) ?? "").trim();
  await page.goto("/");
  await expect(page.locator("main").getByText("In progress")).toBeVisible();
  await page.getByRole("button", { name: "Resume" }).click();
  await expect(latin).toHaveText(sentence);
});

test("the theme is remembered, and the layout fits the screen", async ({ page }) => {
  await fresh(page, placed);
  await page.goto("/");
  await expect(page.getByRole("list").getByText("Translate 5 sentences")).toBeVisible();
  await page.getByRole("button", { name: "Switch to light theme" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await page.getByRole("button", { name: "Switch to dark theme" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");

  // No sideways scrolling at this width, and the right navigation for the device.
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
  if (phone(page)) {
    await expect(page.locator("aside")).toBeHidden();
    await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
    await page.getByRole("button", { name: "More", exact: true }).click();
    await expect(page.getByRole("link", { name: "Settings" }).last()).toBeVisible();
  } else {
    await expect(page.locator("aside")).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Main" })).toBeHidden();
  }
  await page.screenshot({ path: `test-results/today-${phone(page) ? "phone" : "desktop"}.png` });
});

test("the login page explains local mode, and unknown pages are handled", async ({ page }) => {
  await page.goto("/login");
  await expect(page.getByRole("heading", { name: "Read Latin, a little every day." })).toBeVisible();
  await expect(page.getByText("Sign-in is not configured")).toBeVisible();
  await page.getByRole("link", { name: "Open Lingua" }).click();
  await expect(page).toHaveURL(/\/$/);
  const missing = await page.goto("/no-such-page");
  expect(missing?.status()).toBe(404);
  errors = []; // the browser logs the 404 itself
});

test("the tutor: asked from anywhere, answers as it writes, cites passages you can open, and takes feedback", async ({ page }) => {
  await fresh(page, placed);
  await page.request.post("/api/tutor/clear", { data: {} });
  await page.goto("/words");
  await page.getByRole("button", { name: "Ask the Latin tutor" }).click();
  const panel = page.getByRole("complementary", { name: "Latin tutor" });
  await expect(panel.getByText("Ask me anything about Latin.")).toBeVisible();
  await expect(panel.getByText("Your record, no sentence open")).toBeVisible();
  await expect(panel.getByRole("button", { name: /What should I work on next\?/ })).toBeVisible();

  const box = panel.getByLabel("Your question for the tutor");
  await expect(box).toBeFocused();
  await box.fill("What is an ablative absolute?");
  await box.press("Enter");
  await expect(panel.getByRole("heading", { name: "What is an ablative absolute?" })).toBeVisible();
  await expect(panel.getByText("standing apart from the main clause")).toBeVisible();

  // Passage 1 was given to the tutor, so it opens; passage 9 never was, so it stays plain text.
  const cite = panel.getByRole("button", { name: "Open passage 1" });
  await expect(cite).toBeVisible();
  await expect(panel.getByText("Compare [9].")).toBeVisible();
  await cite.click();
  await expect(panel.locator(".leaf p.latin-sm")).toBeVisible();

  await panel.getByRole("button", { name: "This helped" }).click();
  await expect(panel.getByRole("button", { name: "This helped" })).toHaveAttribute("aria-pressed", "true");

  // The conversation is kept when the panel is closed, and the button gets the focus back.
  await page.keyboard.press("Escape");
  await expect(panel).toBeHidden();
  await expect(page.getByRole("button", { name: "Ask the Latin tutor" })).toBeFocused();
  await page.getByRole("button", { name: "Ask the Latin tutor" }).click();
  await expect(panel.getByRole("heading", { name: "What is an ablative absolute?" })).toBeVisible();
  await expect(panel.getByRole("button", { name: "This helped" })).toHaveAttribute("aria-pressed", "true");

  // What it explained can be drilled in one tap.
  await panel.getByRole("button", { name: "Drill: Ablative absolute" }).click();
  await expect(page).toHaveURL(/\/session$/);
  await expect(page.getByText("Before you begin")).toBeVisible();
  await page.getByRole("button", { name: "Begin" }).click();
  await expect(page.locator("p.latin")).toBeVisible();

  // In the middle of a sentence it says what it can see, and that it will only give hints.
  if (phone(page)) await page.getByRole("button", { name: "Ask the Latin tutor" }).click();
  await expect(panel.getByText("Hints only")).toBeVisible();
  await expect(panel.getByRole("button", { name: "Give me a hint without the answer" })).toBeVisible();

  // A word hands its own question to the tutor.
  await panel.getByRole("button", { name: "Close the tutor" }).click();
  await page.locator(MAIN).first().click();
  await page.getByRole("button", { name: "Ask tutor", exact: true }).click();
  await expect(panel.getByLabel("Your question for the tutor")).toHaveValue(/What is “.+” doing in this sentence\?/);
  await panel.getByRole("button", { name: "Close the tutor" }).click();
  await page.getByRole("button", { name: "End", exact: true }).click();
});

test("starting something else part-way through a session asks first", async ({ page }) => {
  await fresh(page, placed);
  await practise(page);
  await page.getByLabel("Your translation").fill("an answer");
  await page.getByLabel("Your translation").press("Enter");
  await page.getByRole("button", { name: "Continue" }).click();

  // One sentence is done: going to Drill and starting the warm-up would end the session.
  await open(page, "Practise");
  await page.getByRole("button", { name: /Forms warm-up/ }).click();
  const dialog = page.getByRole("alertdialog");
  await expect(dialog.getByText("Leave what you are doing?")).toBeVisible();
  await expect(dialog.getByText(/Practice \(1 of 5 done\)/)).toBeVisible();
  await dialog.getByRole("button", { name: "Keep going" }).click();
  await expect(dialog).toBeHidden();
  await expect(page).toHaveURL(/\/practise$/);

  // Saying yes starts the new thing.
  await page.getByRole("button", { name: /Forms warm-up/ }).click();
  await dialog.getByRole("button", { name: "Start the new one" }).click();
  await expect(page).toHaveURL(/\/session$/);
  await expect(page.getByText("A quick check")).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();

  // With nothing in progress, the session page goes back to today instead of a dead end.
  await page.goto("/session");
  await expect(page).toHaveURL(/\/$/);
  await expect(page.getByRole("list").getByText(/of 5 done today/)).toBeVisible();
});

test("on a tablet in portrait the More menu opens", async ({ page }) => {
  await page.setViewportSize({ width: 800, height: 1100 });
  await fresh(page, placed);
  await page.goto("/");
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.getByRole("button", { name: "More", exact: true }).click();
  await expect(page.getByRole("link", { name: "Settings" }).last()).toBeVisible();
  await page.getByRole("link", { name: "Progress" }).last().click();
  await expect(page.getByRole("heading", { name: "Progress" })).toBeVisible();
  await expect(page.getByText("Words you have shown", { exact: true }).first()).toBeVisible();
});

test("a page that does not exist says so and offers a way back", async ({ page }) => {
  await page.goto("/no-such-page");
  await expect(page.getByRole("heading", { name: "There is no page here" })).toBeVisible();
  await page.getByRole("link", { name: "Go to today" }).click();
  await expect(page).toHaveURL(/\/$/);
  errors = []; // the browser logs the 404 itself
});

test("the day starts with reading: one button opens the recommended book, and the path is shown", async ({ page }) => {
  await fresh(page, placed);
  await page.goto("/");
  await expect(page.getByText("Next up")).toBeVisible();
  await expect(page.getByRole("list").getByText("Read 2 passages in John")).toBeVisible();
  await page.getByRole("button", { name: "Begin" }).click();

  // No book was chosen: it opens John, the easiest, at the beginning.
  await expect(page.getByRole("heading", { name: /^John, from John 1:1/ })).toBeVisible();
  await expect(page.locator("p.latin-sm")).toHaveCount(4);
  await page.getByRole("button", { name: "I have read it" }).click();
  await page.getByRole("button", { name: "I followed it all" }).click();
  // One sentence is asked for as a check on that.
  await expect(page.getByText("From the passage: one to translate, as a check")).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();
  await page.getByRole("button", { name: "Done" }).click();
  // The passage's ending offers the next step of the plan, which is the second passage.
  await expect(page.getByRole("heading", { name: "Passage read" })).toBeVisible();
  await expect(page.getByText("Next in today’s plan")).toBeVisible();
  await page.getByRole("button", { name: "Back to today" }).click();
  await expect(page.getByRole("list").getByText("1 of 2 read today")).toBeVisible();

  // The Read page shows where you are, and the books in order of difficulty.
  await open(page, "Read");
  await expect(page.getByText("Carry on reading")).toBeVisible();
  await expect(page.getByText("The path")).toBeVisible();
  const rows = page.locator(".card", { hasText: "The path" }).locator(".row");
  await expect(rows.first()).toContainText("John");
  await expect(rows.first().getByText("Reading", { exact: true })).toBeVisible();
  await expect(page.getByText("hard for now").first()).toBeVisible();
  await expect(page.getByText("Only partly available")).toBeVisible();
  await page.getByRole("button", { name: /Carry on reading/ }).click();
  await expect(page.getByRole("heading", { name: /^John, from John 1:/ })).toBeVisible();
  await page.getByRole("button", { name: "Leave" }).click();

  // The day's amounts are settings of their own.
  await open(page, "Settings");
  await page.getByRole("radiogroup", { name: "Passages to read each day" }).getByRole("radio", { name: "1" }).click();
  await expect(page.getByText("Saved.")).toBeVisible();
  await open(page, "Today");
  await expect(page.getByRole("list").getByText("Read a passage in John")).toBeVisible();
});

test("reading preferences: the Latin changes at once, survives a reload, and follows the account", async ({ page }) => {
  await fresh(page, placed);
  await page.goto("/settings");
  const preview = page.getByLabel("How the Latin will look").locator("p.latin");
  const size = () => preview.evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
  const scale = () => page.evaluate(() => document.documentElement.style.getPropertyValue("--reading-scale"));
  const before = await size();

  await page.getByRole("radiogroup", { name: "Text size" }).getByRole("radio", { name: "Largest" }).click();
  await expect.poll(size).toBeGreaterThan(before * 1.25);
  await page.getByRole("radiogroup", { name: "Typeface" }).getByRole("radio", { name: "Sans" }).click();
  await expect.poll(() => preview.evaluate((el) => getComputedStyle(el).fontFamily)).toMatch(/manrope/i);
  await page.getByRole("radiogroup", { name: "Line spacing" }).getByRole("radio", { name: "Open" }).click();
  await expect(page.getByRole("radiogroup", { name: "Line spacing" }).getByRole("radio", { name: "Open" })).toHaveAttribute("aria-checked", "true");

  // It is kept with the account.
  await expect.poll(async () => (await (await page.request.get("/api/settings")).json()).reading).toEqual({ font: "sans", size: "xl", spacing: "loose", weight: "regular", punctuation: "on", macrons: "off", audio: "off" });

  // After a reload it is already in place, and the Latin of a sentence uses it.
  await page.reload();
  expect(await scale()).toBe("1.135");
  await practise(page);
  const latin = page.locator("p.latin").first();
  await expect(latin).toBeVisible();
  expect(await latin.evaluate((el) => getComputedStyle(el).fontFamily)).toMatch(/manrope/i);
  expect(await latin.evaluate((el) => parseFloat(getComputedStyle(el).lineHeight) / parseFloat(getComputedStyle(el).fontSize))).toBeCloseTo(1.78, 1);

  // A device that has never seen the choice picks it up from the account.
  await page.evaluate(() => localStorage.removeItem("lingua-reading"));
  await page.reload();
  await expect.poll(scale).toBe("1.135");

  // And it can be put back.
  await page.goto("/settings");
  await page.getByRole("button", { name: "Reset" }).click();
  await expect.poll(scale).toBe("1");
  await expect(page.getByRole("button", { name: "Reset" })).toBeHidden();
  expect(errors).toEqual([]);
});

test("the tutor has a page of its own: the same conversation with room, and nothing to open beside it", async ({ page }) => {
  await fresh(page, placed);
  await page.request.post("/api/tutor/clear", { data: {} });
  // A question asked in the column beside a page...
  await page.goto("/words");
  await page.getByRole("button", { name: "Ask the Latin tutor" }).click();
  const panel = page.getByRole("complementary", { name: "Latin tutor" });
  const box = panel.getByLabel("Your question for the tutor");
  await box.fill("What is an ablative absolute?");
  await box.press("Enter");
  await expect(panel.getByText("standing apart from the main clause")).toBeVisible();
  // ...is there on the tutor's page, reached from the column itself.
  await panel.getByRole("link", { name: "Open the tutor as a page" }).click();
  await expect(page).toHaveURL(/\/tutor$/);
  await expect(page.getByRole("heading", { name: "Tutor", level: 1 })).toBeVisible();
  await expect(panel).toBeHidden();
  await expect(page.getByRole("button", { name: "Ask the Latin tutor" })).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "What is an ablative absolute?" })).toBeVisible();

  // Another question goes on from there, and the passage it cites opens in place.
  const ask = page.getByLabel("Your question for the tutor");
  await ask.fill("And in John 3:16?");
  await ask.press("Enter");
  await expect(page.getByRole("heading", { name: "And in John 3:16?" })).toBeVisible();
  await expect(page.getByRole("button", { name: "This helped" })).toHaveCount(2);
  await expect(page.getByRole("button", { name: "Open passage 1" }).last()).toBeVisible();

  // Starting again empties it, and says what can be asked.
  await page.getByRole("button", { name: "Start a new conversation" }).click();
  await expect(page.getByText("What would you like to work on?")).toBeVisible();
  await expect(page.getByRole("button", { name: /Take me through John 1:1 word by word/ })).toBeVisible();

  // It is a place like any other: in the navigation, and the column opens again elsewhere.
  await open(page, "Today");
  await expect(page.getByRole("button", { name: "Ask the Latin tutor" })).toBeVisible();
  await open(page, "Tutor");
  await expect(page).toHaveURL(/\/tutor$/);
});

test("the tutor says what it found while it works, and a citation takes you to the sentence", async ({ page }) => {
  await fresh(page, placed);
  await page.request.post("/api/tutor/clear", { data: {} });
  await practise(page);
  await expect(page.locator("p.latin").first()).toBeVisible();
  await page.getByRole("button", { name: "Ask the Latin tutor" }).click();
  const panel = page.getByRole("complementary", { name: "Latin tutor" });
  const box = panel.getByLabel("Your question for the tutor");
  await box.fill("What is the main verb doing?");
  await box.press("Enter");

  // Before a word of the answer: the passages it will be built from.
  const found = panel.getByLabel("Passages found");
  await expect(found).toBeVisible();
  await expect(found.locator(".chip")).not.toHaveCount(0);
  await expect(panel.getByText(/Reading (the passage|\d+ passages) and writing/)).toBeVisible();
  // Then the answer, and the waiting line goes.
  await expect(panel.getByRole("button", { name: "Open passage 1" })).toBeVisible();
  await expect(found).toBeHidden();

  // Passage 1 is the sentence on screen: opening it marks it there.
  const sentence = page.locator("#main [data-cite]").first();
  await panel.getByRole("button", { name: "Open passage 1" }).click();
  await expect(panel.locator(".leaf p.latin-sm")).toBeVisible();
  if (phone(page)) {
    // On a phone the tutor covers the page, so nothing moves until asked; then it gets out of the way.
    await expect(sentence).not.toHaveClass(/flash/);
    await panel.getByRole("button", { name: "Show in the text" }).click();
    await expect(panel).toBeHidden();
  }
  await expect(sentence).toHaveClass(/flash/);
  await expect(sentence).toBeInViewport();
  expect(errors).toEqual([]);
});

test("keyboard: the shortcuts list, going to a page, stepping through sentences, and the tutor's edge", async ({ page }) => {
  test.skip(phone(page), "a phone has no keyboard");
  await fresh(page, placed);
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();

  // ? lists every key; Esc closes it and nothing underneath reacts.
  await page.keyboard.press("?");
  const help = page.getByRole("dialog", { name: "Keyboard shortcuts" });
  await expect(help).toBeVisible();
  await expect(help.getByText("Next sentence of the text on screen")).toBeVisible();
  await page.keyboard.press("t");
  await expect(page.getByRole("complementary", { name: "Latin tutor" })).toBeHidden();
  await page.keyboard.press("Escape");
  await expect(help).toBeHidden();

  // G then a letter goes to a page.
  await page.keyboard.press("g");
  await page.keyboard.press("r");
  await expect(page).toHaveURL(/\/read$/);
  await expect(page.getByRole("heading", { name: "Read", level: 1 })).toBeVisible();

  // / opens search; typing there does not trigger shortcuts.
  await page.keyboard.press("/");
  const search = page.getByPlaceholder("Jump to a page, a book, a skill or a Latin word");
  await expect(search).toBeFocused();
  await page.keyboard.type("keyboard");
  await expect(page.getByText("Keyboard shortcuts")).toBeVisible();
  await expect(page).toHaveURL(/\/read$/);
  await page.keyboard.press("Escape");

  // T opens the tutor; the edge of the page closes and opens it too.
  const panel = page.getByRole("complementary", { name: "Latin tutor" });
  await page.keyboard.press("t");
  await expect(panel).toBeVisible();
  await page.locator(".edge").hover();
  await page.getByRole("button", { name: "Hide the tutor column" }).click();
  await expect(panel).toBeHidden();
  await page.locator(".edge").hover();
  await page.getByRole("button", { name: "Show the tutor column" }).click();
  await expect(panel).toBeVisible();
  await panel.getByRole("button", { name: "Close the tutor" }).click();

  // ] and [ step through the sentences of a passage.
  const started = await page.request.post("/api/action", { data: { type: "read", book_id: null } });
  expect(started.ok()).toBe(true);
  await page.goto("/session");
  const sentences = page.locator("#main [data-cite]");
  await expect(sentences.first()).toBeVisible();
  await page.locator("h1").click();
  await page.keyboard.press("]");
  await expect(sentences.nth(0)).toHaveClass(/flash/);
  await page.keyboard.press("]");
  await expect(sentences.nth(1)).toHaveClass(/flash/);
  await page.keyboard.press("[");
  await expect(sentences.nth(0)).toHaveClass(/flash/);
  expect(errors).toEqual([]);
});

test("pages show what they had at once on a second visit, and pointing at a link fetches its data", async ({ page }) => {
  test.skip(phone(page), "hover needs a pointer");
  await fresh(page, placed);
  await page.goto("/");
  await expect(page.getByText("Today’s plan")).toBeVisible();
  // Pointing at Words asks for its data before the click.
  const asked = page.waitForRequest((r) => r.url().endsWith("/api/words"));
  await page.locator("aside").getByRole("link", { name: "Words" }).hover();
  await asked;
  await page.locator("aside").getByRole("link", { name: "Words" }).click();
  await expect(page.getByRole("heading", { name: "Words", level: 1 })).toBeVisible();
  // Coming back to Today, the plan is there straight away: no skeleton in between.
  await page.locator("aside").getByRole("link", { name: "Today" }).click();
  await expect(page.getByText("Today’s plan")).toBeVisible();
  await expect(page.locator(".skeleton")).toHaveCount(0);
  expect(errors).toEqual([]);
});

test("a newcomer with some Latin takes the placement check, and it sets where they start", async ({ page }) => {
  await fresh(page);
  await page.goto("/");
  await expect(page.getByText("Have you read Latin before?")).toBeVisible();
  await page.getByRole("button", { name: /take the two-minute check/ }).click();
  await expect(page).toHaveURL(/\/session$/);
  await expect(page.getByText("Placement check").first()).toBeVisible();
  await expect(page.getByText(/Eight short sentences/)).toBeVisible();
  // Each sentence is a question, not something to rate: which of these verses is it? Someone
  // who cannot tell says so, and is started at the beginning.
  for (let i = 0; i < 8; i++) {
    await expect(page.getByText(`${i + 1} / 8`)).toBeVisible();
    await expect(page.getByText("Which of these says what the Latin says?")).toBeVisible();
    await expect(page.getByRole("button", { name: "Show the translation" })).toHaveCount(0);
    await page.getByRole("button", { name: "I cannot tell" }).click();
  }
  await expect(page.getByRole("heading", { name: "Your starting point" })).toBeVisible();
  // One scale: the starting point is given as a band, not as a number out of 100.
  await expect(page.getByText(/start at about Gradus I /)).toBeVisible();
  await expect(page.getByText(/of 100/)).toHaveCount(0);
  const level = (await (await page.request.get("/api/settings")).json()).level;
  expect(level).toBe(6);
  await page.getByRole("link", { name: "Back to today" }).click();
  // Having been placed, the question is not asked again, and nothing was recorded as work.
  await expect(page.getByText("Today’s plan")).toBeVisible();
  await expect(page.getByText("Have you read Latin before?")).toHaveCount(0);
  await expect(page.getByText("0 sentences in the past year")).toBeVisible();

  // Choosing a starting point by hand does the same.
  await fresh(page);
  await page.goto("/");
  await page.getByRole("button", { name: /Reading with help/ }).click();
  await expect(page.getByText("Your starting point is set.")).toBeVisible();
  await expect(page.getByText("Have you read Latin before?")).toHaveCount(0);
  expect((await (await page.request.get("/api/settings")).json()).level).toBe(40);
});

test("practise is one place: each way is explained, review shows what is due, and any step of the plan can be started", async ({ page }) => {
  await fresh(page, placed);
  await page.goto("/");
  await open(page, "Practise");
  await expect(page.getByRole("heading", { name: "Practise", level: 1 })).toBeVisible();
  // Nothing due: review says so and cannot be started, instead of failing when pressed.
  const review = page.getByRole("button", { name: /^Review/ });
  await expect(review).toBeDisabled();
  await expect(review.getByText("Nothing due")).toBeVisible();
  await expect(page.getByRole("button", { name: /^Translate/ })).toContainText("This is the one that moves your level.");
  await expect(page.getByRole("button", { name: /^Write Latin/ })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Sentences written for you" })).toBeVisible();

  // On Today the rows of the plan are buttons: the third thing can be done first.
  await open(page, "Today");
  await page.getByRole("button", { name: "Start: Translate 5 sentences" }).click();
  await expect(page).toHaveURL(/\/session$/);
  await expect(page.getByText("1 / 5")).toBeVisible();
  // Miss it, so that something is due.
  await page.getByLabel("Your translation").fill("no idea 5");
  await page.getByLabel("Your translation").press("Enter");
  await expect(page.getByText("Partly understood")).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();
  await page.getByRole("link", { name: "Back to today" }).click();
  await expect(page.getByRole("button", { name: "Nothing is due for review" })).toBeDisabled();

  // A message that says where to go has a button that goes there.
  await page.request.post("/api/scope", { data: { items: [{ book_id: 25, from: 1, to: 1 }] } });
  await open(page, "Practise");
  // The drills are behind one picker: pairs first, then a tab for each kind of skill.
  await page.getByRole("tab", { name: "Constructions" }).click();
  const sparse = page.locator(".row").filter({ has: page.getByRole("button", { name: "Drill Ablative absolute" }) });
  if (await sparse.getByRole("button", { name: "Drill Ablative absolute" }).isEnabled()) {
    await sparse.getByRole("button", { name: "Drill Ablative absolute" }).click();
  }
  await page.request.post("/api/scope", { data: { items: [] } });
});

test("writing Latin: the Latin is held back, the words can be asked for, and it is compared afterwards", async ({ page }) => {
  await fresh(page, placed);
  await page.goto("/practise");
  await page.getByRole("button", { name: /^Write Latin/ }).click();
  await expect(page).toHaveURL(/\/session$/);
  await expect(page.getByText("Write Latin").first()).toBeVisible();
  await expect(page.getByRole("heading", { name: "Writing Latin" })).toBeVisible();
  await page.getByRole("button", { name: "Got it" }).click();
  // Only the English is on the page.
  await expect(page.locator("p.latin")).toHaveCount(0);
  await page.getByRole("button", { name: "Show the words" }).click();
  await expect(page.getByLabel("Words to use").locator("li").first()).toBeVisible();
  await page.getByLabel("Your Latin").fill("nescio quid dicam");
  await page.getByLabel("Your Latin").press("Enter");
  // Now the Vulgate's own words are shown to compare with.
  await expect(page.getByText("The Vulgate has")).toBeVisible();
  await expect(page.locator(MAIN).first()).toBeVisible();
  await expect(page.getByText("Good Latin")).toBeVisible();
  await expect(page.getByText("How close was your Latin?")).toHaveCount(0);
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByRole("button", { name: "End", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Session complete" })).toBeVisible();
});

test("grammar: tables of forms, long marks on request, and each construction with an example to drill", async ({ page }) => {
  await fresh(page, placed);
  await page.goto("/");
  await open(page, "Grammar");
  await expect(page.getByRole("heading", { name: "Grammar", level: 1 })).toBeVisible();
  // It opens on what the cases are for; each section is a tab.
  await expect(page.getByRole("tab", { name: "Cases", exact: true })).toHaveAttribute("aria-selected", "true");
  await expect(page.getByText("fīlius Deī").or(page.getByText("filius Dei")).first()).toBeVisible();
  await page.getByRole("tab", { name: "Nouns", exact: true }).click();
  await expect(page).toHaveURL(/#nouns$/);
  const first = page.locator(".card", { hasText: "First declension" });
  await expect(first.getByRole("cell", { name: "terrarum" })).toBeVisible();
  await page.getByLabel("Mark long vowels").check();
  await expect(first.getByRole("cell", { name: "terrārum" })).toBeVisible();
  // Verbs: the tenses of a mood sit side by side, and another verb is one press away.
  await page.getByRole("tab", { name: "Verbs", exact: true }).click();
  await page.getByRole("radio", { name: /mittō/ }).click();
  await expect(page.getByRole("cell", { name: "mīsērunt" })).toBeVisible();
  await page.getByRole("radio", { name: /nōlō/ }).click();
  await expect(page.getByText("nōlī, nōlīte")).toBeVisible();
  await page.getByRole("tab", { name: "Prepositions", exact: true }).click();
  await expect(page.getByText("With the ablative")).toBeVisible();
  await page.getByRole("tab", { name: "Little words", exact: true }).click();
  await expect(page.getByText("surely not …?")).toBeVisible();
  await page.getByRole("tab", { name: "Numbers", exact: true }).click();
  await expect(page.getByRole("cell", { name: "quadrāgintā" })).toBeVisible();
  // No section makes the page scroll sideways.
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
  // A construction has its explanation and an example whose words open, and can be drilled from here.
  await page.getByRole("tab", { name: "Constructions", exact: true }).click();
  const abl = page.locator("article", { hasText: "Ablative absolute" }).first();
  await expect(abl.locator("p.latin-sm")).toBeVisible();
  await abl.locator(".word").first().click();
  await expect(abl.locator(".inset").getByText("—")).toBeVisible();
  await abl.getByRole("button", { name: "Drill Ablative absolute" }).click();
  await expect(page.getByText("Before you begin")).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();
  // Practise links each skill to its place here.
  await page.goto("/practise");
  await page.getByRole("tab", { name: "Constructions" }).click();
  await page.getByRole("link", { name: "Explain Ablative absolute" }).click();
  await expect(page).toHaveURL(/\/grammar#syn\.abl_absolute$/);
  await expect(page.locator("article", { hasText: "Ablative absolute" }).first()).toBeInViewport();
});

test("punctuation, reminders and milestones", async ({ page }) => {
  await fresh(page, placed);
  await practise(page);
  const latin = page.locator("p.latin");
  await expect(latin).toBeVisible();
  // A sentence starts with a capital and ends with a mark, unless the bare text is asked for.
  await expect(latin).toHaveText(/^[A-Z].*[.?:]\s*$/);
  await page.goto("/settings");
  await page.getByRole("radiogroup", { name: "Punctuation and capitals" }).getByRole("radio", { name: "Off" }).click();
  await expect(page.getByText("Saved.")).toBeVisible();
  // With no mail service on this server, the email reminder says so; the calendar file still works.
  await expect(page.getByText("This server has no mail service set up")).toBeVisible();
  const download = page.waitForEvent("download");
  await page.getByRole("button", { name: "Add to calendar" }).click();
  expect((await download).suggestedFilename()).toBe("lingua-daily.ics");
  await page.goto("/session");
  await expect(latin).toHaveText(/[a-z]\s*$/);
  await page.getByRole("button", { name: "End", exact: true }).click();

  await open(page, "Progress");
  await expect(page.getByText("Next milestones")).toBeVisible();
  await expect(page.getByText("Your first passage")).toBeVisible();
  await expect(page.getByText("Passages read").first()).toBeVisible();
});

test("a passage opens with every word closed, reading on has no questions, and a new construction is explained once", async ({ page }) => {
  await fresh(page, { explain_new: true });
  await page.goto("/read");
  const john = page.locator(".row", { hasText: "John" }).first();
  await john.getByRole("button", { name: "John: keep reading with no questions" }).click();
  await expect(page).toHaveURL(/\/session$/);
  await expect(page.getByText("Reading on", { exact: true })).toBeVisible();

  // No meanings come before the reading: a word shows its meaning when it is looked up, and is stored.
  await expect(page.getByLabel("New words in this passage")).toHaveCount(0);
  await page.locator("p.latin-sm .word").nth(1).click();
  await expect(page.locator(".inset").getByText("—")).toHaveCount(0);
  await page.getByRole("button", { name: "Look up" }).click();
  await expect(page.locator(".inset").getByText("—").last()).toBeVisible();
  await expect(page.getByText("1 word stored so far.")).toBeVisible();

  // The tall first letter is part of its word, so the word's highlight is as tall as the letter.
  const first = page.locator("p.latin-sm.versal .word").first();
  const second = page.locator("p.latin-sm.versal .word").nth(1);
  expect((await first.boundingBox())!.height).toBeGreaterThan((await second.boundingBox())!.height * 1.15);

  // No questions: the next passage follows, and the place moves on.
  const title = await page.getByRole("heading", { level: 1 }).textContent();
  await page.getByRole("button", { name: "Next passage" }).click();
  await expect(page.getByRole("heading", { level: 1 })).not.toHaveText(title!);
  await expect(page.getByText("Reading on", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Leave" }).click();

  // In practice, the first construction a beginner meets is explained before its sentence.
  await practise(page);
  // A sentence of nothing but the plainest grammar brings no explanation: pass over those.
  const card = page.getByText("New in the next sentence");
  const shown = async () => ((await page.locator("p.latin").count()) > 0 ? ((await page.locator("p.latin").first().textContent()) ?? "") : "");
  for (let i = 0; i < 4; i++) {
    await expect(card.or(page.locator(MAIN).first())).toBeVisible();
    if (await card.isVisible()) break;
    const latin = await shown();
    await page.getByRole("button", { name: "Skip" }).click();
    await expect(async () => expect(await shown()).not.toBe(latin)).toPass();
  }
  await expect(page.getByText("New in the next sentence")).toBeVisible();
  await expect(page.locator("p.latin")).toHaveCount(0);
  await page.getByRole("button", { name: "Show the sentence" }).click();
  await expect(page.locator(MAIN).first()).toBeVisible();

  // After a sentence there is a verdict and a score, and no running level.
  await page.getByRole("button", { name: "Show answer" }).click();
  await expect(page.getByText("The answer", { exact: true })).toBeVisible();
  await expect(page.getByText(/Level \d/)).toHaveCount(0);
});
