import type { NextRequest } from "next/server";

/** The public address of this site, when set. Redirects after sign-in go here and nowhere else. */
const SITE = (process.env.NEXT_PUBLIC_SITE_URL ?? process.env.SITE_URL ?? "").replace(/\/$/, "");

/**
 * The address the browser used to reach this app, for building redirects. With SITE_URL set
 * it is always that. Otherwise it is the request's own Host header; headers a proxy or a
 * caller could add (such as X-Forwarded-Host) are not trusted to choose where to send someone.
 */
export function publicOrigin(request: NextRequest): string {
  if (SITE) return SITE;
  const host = request.headers.get("host");
  if (!host) return request.nextUrl.origin;
  return `${request.nextUrl.protocol}//${host}`;
}
