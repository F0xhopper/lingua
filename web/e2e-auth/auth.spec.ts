import { expect, test, type Page } from "@playwright/test";

const MAIL = process.env.MAILPIT_URL ?? "http://127.0.0.1:54324";

/** The sign-in link from the newest email to an address, read from the local mail catcher. */
async function linkFor(page: Page, address: string): Promise<string> {
  for (let i = 0; i < 40; i++) {
    const list = await (await page.request.get(`${MAIL}/api/v1/messages`)).json();
    const hit = (list.messages ?? []).find((m: { To: { Address: string }[] }) => m.To.some((t) => t.Address === address));
    if (hit) {
      const msg = await (await page.request.get(`${MAIL}/api/v1/message/${hit.ID}`)).json();
      const link = String(msg.HTML).match(/href="([^"]*\/auth\/v1\/verify[^"]*)"/)?.[1];
      if (link) return link.replaceAll("&amp;", "&");
    }
    await page.waitForTimeout(250);
  }
  throw new Error(`no sign-in email arrived for ${address}`);
}

async function signIn(page: Page, address: string) {
  await page.request.delete(`${MAIL}/api/v1/messages`);
  await page.goto("/login");
  await page.getByLabel("Email address").fill(address);
  await page.getByRole("button", { name: "Email me a sign-in link" }).click();
  await expect(page.getByText("Check your inbox.")).toBeVisible();
  await page.goto(await linkFor(page, address));
}

test("pages are closed until you sign in, and the API refuses requests without a token", async ({ page }) => {
  for (const path of ["/", "/words", "/session", "/settings"]) {
    await page.goto(path);
    await expect(page).toHaveURL(/\/login$/);
  }
  await expect(page.getByRole("heading", { name: "Read Latin, a little every day." })).toBeVisible();
  await expect(page.getByRole("button", { name: "Continue with GitHub" })).toBeVisible();
  const res = await page.request.get("/api/today");
  expect(res.status()).toBe(401);
  expect((await res.json()).error).toContain("Sign in");
  expect((await page.request.get("/api/health")).status()).toBe(200);
});

test("sign in by emailed link, use the app, stay signed in, and sign out", async ({ page }) => {
  await signIn(page, "allowed@lingua.test");
  await expect(page).toHaveURL(/\/$/);
  await expect(page.locator("aside").getByRole("button", { name: "Sign out" })).toBeVisible();

  // Progress is stored against the account.
  await expect(page.getByRole("list").getByText("Translate 5 sentences")).toBeVisible();
  await page.locator("aside").getByRole("link", { name: "Practise" }).click();
  await page.getByRole("button", { name: /^Translate/ }).click();
  await expect(page.locator("p.latin")).toBeVisible();
  const sentence = ((await page.locator("p.latin").textContent()) ?? "").trim();

  // The session survives a reload, and the login page sends a signed-in learner home.
  await page.reload();
  await expect(page.locator("p.latin")).toHaveText(sentence);
  await page.goto("/login");
  await expect(page).toHaveURL(/\/$/);
  await expect(page.getByRole("button", { name: "Resume" })).toBeVisible();

  await page.locator("aside").getByRole("button", { name: "Sign out" }).click();
  await expect(page).toHaveURL(/\/login$/);
  await page.goto("/");
  await expect(page).toHaveURL(/\/login$/);

  // Signing in again, on a clean browser, finds the same session.
  await signIn(page, "allowed@lingua.test");
  await page.getByRole("button", { name: "Resume" }).click();
  await expect(page.locator("p.latin")).toHaveText(sentence);
});

test("an account that is not on the allow list can sign in but is told it has no access", async ({ page }) => {
  await signIn(page, "stranger@lingua.test");
  await expect(page.getByText("This account has not been given access to Lingua.").first()).toBeVisible();
  const state = await page.evaluate(async () => (await fetch("/api/state")).status);
  expect(state).toBe(401); // no token attached: the API never trusts the cookie alone
});

test("a bad or reused sign-in link is explained on the login page", async ({ page }) => {
  await page.goto("/auth/callback?code=not-a-real-code");
  await expect(page).toHaveURL(/\/login\?error=/);
  await expect(page.locator("p[role=alert]")).toContainText("expired or was already used");
  await page.goto("/auth/callback");
  await expect(page.locator("p[role=alert]")).toContainText("incomplete");
});
