"use client";

import Link from "next/link";
import { useState } from "react";
import { ArrowRight } from "lucide-react";
import { Logo } from "@/components/ornaments";
import { AUTH_ENABLED, EMAIL_LOGIN, ENTERPRISE_SSO, PROVIDERS } from "@/lib/config";
import { useHydrated } from "@/lib/hooks";
import { supabase } from "@/lib/supabase/client";

const NAMES: Record<string, string> = {
  google: "Google", github: "GitHub", apple: "Apple", azure: "Microsoft", gitlab: "GitLab", discord: "Discord",
  facebook: "Facebook", twitter: "X", linkedin_oidc: "LinkedIn", slack_oidc: "Slack", notion: "Notion",
};

export function Login() {
  const [email, setEmail] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [failure, setMessage] = useState<string | null>(null);
  const [sent, setSent] = useState(false);
  // A failed sign-in comes back here with the reason in the address.
  const hydrated = useHydrated();
  const message = failure ?? (hydrated ? new URLSearchParams(window.location.search).get("error") : null);

  const back = () => `${window.location.origin}/auth/callback`;
  const fail = (e: { message: string } | null) => {
    setBusy(null);
    if (e) setMessage(e.message);
  };

  const oauth = async (provider: string) => {
    setBusy(provider);
    setMessage(null);
    const { error } = await supabase()!.auth.signInWithOAuth({ provider: provider as "google", options: { redirectTo: back() } });
    fail(error);
  };

  const magic = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!email.trim()) return;
    setBusy("email");
    setMessage(null);
    // With single sign-on set up for the address's domain, hand over to the identity provider.
    if (ENTERPRISE_SSO) {
      const domain = email.split("@")[1] ?? "";
      const { data, error } = await supabase()!.auth.signInWithSSO({ domain, options: { redirectTo: back() } });
      if (!error && data?.url) return window.location.assign(data.url);
    }
    const { error } = await supabase()!.auth.signInWithOtp({ email: email.trim(), options: { emailRedirectTo: back() } });
    if (error) return fail(error);
    setBusy(null);
    setSent(true);
  };

  return (
    <main className="flex min-h-dvh items-center justify-center p-5">
      <div className="rise w-full max-w-[400px] p-2">
        <div className="flex items-center gap-3">
          <Logo size={36} />
          <span className="serif text-[32px] font-semibold leading-none tracking-tight">Lingua</span>
        </div>
        <h1 className="title mt-8">Read Latin, a little every day.</h1>
        <p className="mt-2 text-muted">A tutor built on the Vulgate New Testament that works out what you understood and what to show you next.</p>

        <div className="my-7" />

        {!AUTH_ENABLED ? (
          <div>
            <p className="text-muted">Sign-in is not configured, so this copy runs in local mode on this machine.</p>
            <Link href="/" className="btn btn-primary btn-lg mt-5 w-full">
              Open Lingua <ArrowRight size={16} />
            </Link>
          </div>
        ) : sent ? (
          <div role="status">
            <p className="text-[16px] font-semibold">Check your inbox.</p>
            <p className="mt-1 text-muted">
              A sign-in link is on its way to <span className="text-fg">{email}</span>. Open it on this device.
            </p>
            <button className="btn btn-sm btn-quiet mt-4 !px-0" onClick={() => setSent(false)}>
              Use a different address
            </button>
          </div>
        ) : (
          <div className="space-y-2.5">
            {PROVIDERS.map((p) => (
              <button key={p} className="btn btn-lg w-full" onClick={() => oauth(p)} disabled={busy !== null}>
                {busy === p ? "Opening…" : `Continue with ${NAMES[p] ?? p}`}
              </button>
            ))}
            {EMAIL_LOGIN && (
              <>
                {PROVIDERS.length > 0 && <div className="label py-2 text-center">or</div>}
                <form onSubmit={magic} className="space-y-2.5">
                  <input className="field" type="email" required autoComplete="email" inputMode="email" placeholder="you@example.com" value={email} onChange={(e) => setEmail(e.target.value)} aria-label="Email address" />
                  <button className="btn btn-primary btn-lg w-full" disabled={busy !== null}>
                    {busy === "email" ? "Sending…" : ENTERPRISE_SSO ? "Continue" : "Email me a sign-in link"}
                  </button>
                </form>
              </>
            )}
          </div>
        )}

        {message && (
          <p className="inset mt-5 px-3.5 py-2.5 text-[13px]" role="alert">
            {message}
          </p>
        )}
      </div>
    </main>
  );
}
