import { expect, test, type Page } from "@playwright/test";

/** Start each test as a brand-new learner. */
async function fresh(page: Page, settings: Record<string, unknown> = {}) {
  const erased = await page.request.post("/api/account/erase", { data: {} });
  expect(erased.ok()).toBe(true);
  if (Object.keys(settings).length) {
    const saved = await page.request.post("/api/settings", { data: settings });
    expect(saved.ok()).toBe(true);
  }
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
  await page.getByRole("button", { name: "More" }).click();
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

test("a new learner starts at A1, then does a typed sentence from look-up to feedback", async ({ page }) => {
  await fresh(page, { practice_goal: 5 });
  await page.goto("/");

  // There is no placement: a new learner starts at the bottom of A1, with the plan ready.
  await expect(page.getByRole("list").getByText("Read 2 passages in John")).toBeVisible();
  await expect(page.getByRole("list").getByText("Translate 5 sentences")).toBeVisible();
  await expect(page.getByText("A1", { exact: true })).toBeVisible();
  await expect(page.getByText("Beginner, provisional")).toBeVisible();
  await expect(page.getByText("0 sentences in the past year")).toBeVisible();
  await practise(page);

  await expect(page).toHaveURL(/\/session$/);
  const words = page.locator("p.latin .word");
  await expect(words.first()).toBeVisible();
  await expect(page.getByText("1 / 5")).toBeVisible();

  // Nothing is given away until asked for.
  await expect(page.getByText("Douay-Rheims")).toHaveCount(0);
  await words.first().click();
  await page.getByRole("button", { name: "Meaning" }).click();
  await expect(page.locator(".inset").getByText("—")).toBeVisible();
  await expect(words.first()).toHaveAttribute("data-glossed", "true");
  await page.getByRole("button", { name: "Parse" }).click();
  await expect(page.getByRole("button", { name: "Parse" })).toHaveCount(0);
  if ((await words.count()) > 1) {
    await words.nth(1).click();
    await page.getByRole("button", { name: "Not sure" }).click();
    await expect(words.nth(1)).toHaveAttribute("data-unsure", "true");
  }

  // With no model on the server, a typed answer is compared with the reference and self-rated.
  await page.getByLabel("Your translation").fill("my attempt at it");
  await page.getByLabel("Your translation").press("Enter");
  await expect(page.getByText("Douay-Rheims")).toBeVisible();
  await expect(page.getByText("my attempt at it")).toBeVisible();
  await page.getByRole("button", { name: /Mostly/ }).click();

  await expect(page.getByText("You said: mostly")).toBeVisible();
  await expect(page.getByText("Self-rated")).toBeVisible();
  await page.getByRole("button", { name: "Every word" }).click();
  await expect(page.getByRole("button", { name: "Hide the words" })).toBeVisible();

  // Trying again is offered and marked as not counted.
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByText("Second try · not counted")).toBeVisible();
  await page.getByLabel("Your translation").fill("again");
  await page.getByRole("button", { name: "Compare" }).click();
  await page.getByRole("button", { name: /Fully/ }).click();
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

test("quick mode: read, reveal, mark a word and rate, through to the end of a session", async ({ page }) => {
  await fresh(page, { ...placed, practice_goal: 3, answer_mode: "quick" });
  await practise(page);
  for (let i = 0; i < 3; i++) {
    await expect(page.getByRole("button", { name: "Show the translation" })).toBeVisible();
    await page.getByRole("button", { name: "Show the translation" }).click();
    await expect(page.getByText("How well did you read it?")).toBeVisible();
    if (i === 0) {
      await page.locator("p.latin .word").first().click();
      await expect(page.getByText("1 word marked.")).toBeVisible();
    }
    await page.getByRole("button", { name: /Fully/ }).click();
    await expect(page.getByText("You said: fully")).toBeVisible();
    await page.getByRole("button", { name: "Continue" }).click();
    // A quick check may follow a good answer.
    const check = page.getByText("A quick check");
    const next = page.getByRole("button", { name: "Show the translation" });
    const done = page.getByRole("heading", { name: "Session complete" });
    await expect(check.or(next).or(done).first()).toBeVisible();
    if (await check.isVisible()) {
      await page.locator(".card-body .grid button").first().click();
      await page.getByRole("button", { name: "Continue" }).click();
    }
  }
  await expect(page.getByRole("heading", { name: "Session complete" })).toBeVisible();
  await expect(page.getByText("3 sentences, 100% on average.")).toBeVisible();
  await expect(page.getByText("Stored for review")).toBeVisible();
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

  await sentences.nth(0).locator(".word").nth(1).click();
  await page.getByRole("button", { name: "Meaning" }).click();
  await expect(page.getByText("1 word looked up so far.")).toBeVisible();

  await page.getByRole("button", { name: "I have read it" }).click();
  await page.getByRole("button", { name: /Sentence 2:/ }).click();
  await expect(page.getByText("1 sentence marked.")).toBeVisible();
  await page.getByRole("button", { name: "Translate those" }).click();
  await expect(page.getByText("From the passage: 2 to translate, one as a check")).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();

  // The place is kept and the book is now the one being read.
  await open(page, "Read");
  await expect(mark.getByText("Reading", { exact: true })).toBeVisible();
  await expect(mark.getByText(/After Mark/)).toBeVisible();
  await expect(mark.getByRole("button", { name: "Read on" })).toBeVisible();
  await mark.getByRole("button", { name: "Start again" }).click();
  await mark.getByRole("button", { name: "Yes, start again" }).click();
  await expect(mark.getByRole("button", { name: "Begin" })).toBeVisible();
});

test("drills: a card first, then which-is-it before translating; focus and word drills", async ({ page }) => {
  await fresh(page, placed);
  await page.goto("/drill");
  await expect(page.getByRole("heading", { name: "Drill" })).toBeVisible();
  await page.getByRole("button", { name: /Perfect or imperfect\?/ }).click();
  await expect(page.getByText("Before you begin")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Perfect or imperfect?" })).toBeVisible();
  await page.getByRole("button", { name: "Begin" }).click();
  await expect(page.getByText("Before you translate: which of these is in this sentence?")).toBeVisible();
  await page.getByRole("button", { name: "Perfect", exact: true }).click();
  await expect(page.getByText(/Right: |Not this time: /)).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();

  await open(page, "Drill");
  const dative = page.locator("div.row").filter({ has: page.getByRole("button", { name: "Focus on Dative" }) });
  await dative.getByRole("button", { name: "Focus on Dative" }).click();
  await expect(dative.getByRole("button", { name: "Focus on Dative" })).toHaveAttribute("aria-pressed", "true");
  await dative.getByRole("button", { name: "Avoid Dative" }).click();
  await expect(dative.getByRole("button", { name: "Focus on Dative" })).toHaveAttribute("aria-pressed", "false");
  await page.getByRole("button", { name: "Clear focus and avoid" }).click();
  await expect(dative.getByRole("button", { name: "Avoid Dative" })).toHaveAttribute("aria-pressed", "false");

  await page.getByLabel("Word to drill").fill("discipulus");
  await page.getByLabel("Word to drill").press("Enter");
  await expect(page.getByText("Word drill: discipulus")).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();

  // A word that is not in the corpus is reported, not silently ignored.
  await open(page, "Drill");
  await page.getByLabel("Word to drill").fill("zzzz");
  await page.getByLabel("Word to drill").press("Enter");
  await expect(page.getByText('No sentences with "zzzz" in the current sources.')).toBeVisible();
});

test("the forms warm-up, progress and settings", async ({ page }) => {
  await fresh(page, placed);
  await page.goto("/drill");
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
  await expect(page.getByText("A1", { exact: true }).first()).toBeVisible();
  await expect(page.getByText("To reach A2")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Skills" })).toBeVisible();

  await open(page, "Settings");
  await page.getByRole("radio", { name: "Quick" }).click();
  await expect(page.getByText("Read, reveal, and rate yourself.")).toBeVisible();
  await page.getByRole("radiogroup", { name: "Sentences to translate each day" }).getByRole("radio", { name: "15" }).click();
  await page.getByRole("button", { name: "Luke" }).click();
  await expect(page.getByText("Practice and drills draw from: Luke.")).toBeVisible();
  await page.reload();
  await expect(page.getByRole("radio", { name: "Quick" })).toHaveAttribute("aria-checked", "true");
  await expect(page.getByRole("radiogroup", { name: "Sentences to translate each day" }).getByRole("radio", { name: "15" })).toHaveAttribute("aria-checked", "true");
  await expect(page.getByRole("button", { name: "Luke" })).toHaveAttribute("aria-pressed", "true");

  // Practice now comes only from Luke, and the new session length is in force.
  await open(page, "Today");
  await expect(page.getByRole("list").getByText("Translate 15 sentences")).toBeVisible();
  await practise(page);
  await expect(page.getByText(/Luke \d+:\d+/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Show the translation" })).toBeVisible();
  await page.getByRole("button", { name: "End", exact: true }).click();

  // Starting again asks first, then goes back to A1 and keeps the history.
  await open(page, "Settings");
  await page.getByRole("button", { name: "Start again…" }).click();
  await page.getByRole("button", { name: "Yes, start again" }).click();
  await expect(page.getByText("Your level is back at the start of A1.")).toBeVisible();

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
    await page.getByRole("button", { name: "More" }).click();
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
  await page.locator("p.latin .word").first().click();
  await page.getByRole("button", { name: "Ask tutor", exact: true }).click();
  await expect(panel.getByLabel("Your question for the tutor")).toHaveValue(/What is “.+” doing in this sentence\?/);
  await panel.getByRole("button", { name: "Close the tutor" }).click();
  await page.getByRole("button", { name: "End", exact: true }).click();
});

test("starting something else part-way through a session asks first", async ({ page }) => {
  await fresh(page, { ...placed, answer_mode: "quick" });
  await practise(page);
  await page.getByRole("button", { name: "Show the translation" }).click();
  await page.getByRole("button", { name: /Fully/ }).click();
  await page.getByRole("button", { name: "Continue" }).click();

  // One sentence is done: going to Drill and starting the warm-up would end the session.
  await open(page, "Drill");
  await page.getByRole("button", { name: /Forms warm-up/ }).click();
  const dialog = page.getByRole("alertdialog");
  await expect(dialog.getByText("Leave what you are doing?")).toBeVisible();
  await expect(dialog.getByText(/Practice \(1 of 5 done\)/)).toBeVisible();
  await dialog.getByRole("button", { name: "Keep going" }).click();
  await expect(dialog).toBeHidden();
  await expect(page).toHaveURL(/\/drill$/);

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
  await page.getByRole("button", { name: "More" }).click();
  await expect(page.getByRole("link", { name: "Settings" }).last()).toBeVisible();
  await page.getByRole("link", { name: "Progress" }).last().click();
  await expect(page.getByRole("heading", { name: "Progress" })).toBeVisible();
  await expect(page.getByText("Words you have shown", { exact: true })).toBeVisible();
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
