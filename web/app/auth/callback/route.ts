import { NextResponse, type NextRequest } from "next/server";
import { AUTH_ENABLED } from "@/lib/config";
import { publicOrigin } from "@/lib/origin";
import { serverSupabase } from "@/lib/supabase/server";

/** Where the sign-in provider (or the emailed link) sends the learner back to. */
export async function GET(request: NextRequest) {
  const url = request.nextUrl;
  const origin = publicOrigin(request);
  const code = url.searchParams.get("code");
  const failed = (reason: string) => NextResponse.redirect(new URL(`/login?error=${encodeURIComponent(reason)}`, origin));
  if (!AUTH_ENABLED) return NextResponse.redirect(new URL("/", origin));
  const denied = url.searchParams.get("error_description");
  if (denied) return failed(denied);
  if (!code) return failed("The sign-in link was incomplete. Please try again.");
  const supabase = await serverSupabase();
  const { error } = await supabase.auth.exchangeCodeForSession(code);
  if (error) return failed("That sign-in link has expired or was already used. Please try again.");
  return NextResponse.redirect(new URL("/", origin));
}
