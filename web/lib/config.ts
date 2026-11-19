/** Public configuration, read once. With no Supabase project set, the app runs in local mode with no sign-in. */
export const SUPABASE_URL = process.env.NEXT_PUBLIC_SUPABASE_URL ?? "";
export const SUPABASE_KEY = process.env.NEXT_PUBLIC_SUPABASE_PUBLISHABLE_KEY ?? process.env.NEXT_PUBLIC_SUPABASE_ANON_KEY ?? "";
export const AUTH_ENABLED = SUPABASE_URL !== "" && SUPABASE_KEY !== "";

/** Sign-in providers offered on the login page, e.g. "google,github,azure". */
export const PROVIDERS = (process.env.NEXT_PUBLIC_AUTH_PROVIDERS ?? "google,github")
  .split(",")
  .map((p) => p.trim().toLowerCase())
  .filter(Boolean);

/** Set to "1" when the Supabase project has SAML single sign-on configured. */
export const ENTERPRISE_SSO = process.env.NEXT_PUBLIC_ENTERPRISE_SSO === "1";

/** Where the API lives. Empty means same origin, proxied by Next. */
export const API_BASE = (process.env.NEXT_PUBLIC_API_URL ?? "").replace(/\/$/, "");

/** Whether to offer sign-in by an emailed link. Set NEXT_PUBLIC_AUTH_EMAIL=0 to offer providers only. */
export const EMAIL_LOGIN = process.env.NEXT_PUBLIC_AUTH_EMAIL !== "0";
