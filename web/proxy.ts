import { createServerClient } from "@supabase/ssr";
import { NextResponse, type NextRequest } from "next/server";
import { AUTH_ENABLED, SUPABASE_KEY, SUPABASE_URL } from "@/lib/config";
import { publicOrigin } from "@/lib/origin";

/**
 * Runs before every page: refreshes the Supabase session cookie and sends anyone who is
 * not signed in to the login page. The API checks the token itself; this only decides
 * which page to show.
 */
export async function proxy(request: NextRequest) {
  if (!AUTH_ENABLED) return NextResponse.next({ request });

  let response = NextResponse.next({ request });
  const supabase = createServerClient(SUPABASE_URL, SUPABASE_KEY, {
    cookies: {
      getAll: () => request.cookies.getAll(),
      setAll: (list, headers) => {
        for (const { name, value } of list) request.cookies.set(name, value);
        response = NextResponse.next({ request });
        for (const { name, value, options } of list) response.cookies.set(name, value, options);
        for (const [key, value] of Object.entries(headers ?? {})) response.headers.set(key, value);
      },
    },
  });

  // Verifies the token's signature and refreshes it when it has expired.
  const { data } = await supabase.auth.getClaims();
  const signedIn = Boolean(data?.claims?.sub);
  const path = request.nextUrl.pathname;
  const open = path === "/login" || path.startsWith("/auth/");

  const redirect = (to: string) => {
    const res = NextResponse.redirect(new URL(to, publicOrigin(request)));
    // Keep any refreshed cookies on the redirect.
    for (const c of response.cookies.getAll()) res.cookies.set(c);
    return res;
  };
  if (!signedIn && !open) return redirect("/login");
  if (signedIn && path === "/login") return redirect("/");
  return response;
}

export const config = {
  // Everything except the API (which checks tokens itself), Next internals and static files.
  matcher: ["/((?!api/|_next/|favicon.ico|icon|manifest|.*\\.(?:svg|png|jpg|ico|webmanifest)$).*)"],
};
