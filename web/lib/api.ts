import { API_BASE } from "@/lib/config";
import { reloadTo } from "@/lib/hooks";
import { supabase } from "@/lib/supabase/client";

/** An error with a message fit to show the learner. */
export class ApiError extends Error {
  constructor(public status: number, message: string) {
    super(message);
  }
}

async function token(): Promise<string | null> {
  const sb = supabase();
  if (!sb) return null;
  const { data } = await sb.auth.getSession();
  return data.session?.access_token ?? null;
}

/** Headers every API request carries: the learner's clock and, when signed in, their token. */
export async function authHeaders(): Promise<Record<string, string>> {
  const headers: Record<string, string> = { "x-tz-offset": String(-new Date().getTimezoneOffset()) };
  const t = await token();
  if (t) headers.authorization = `Bearer ${t}`;
  return headers;
}

/**
 * POST to an endpoint that answers as a stream of events, calling `on` for each one.
 * Throws an ApiError when the request is refused before the stream starts.
 */
export async function stream(path: string, body: unknown, on: (event: string, data: unknown) => void, signal?: AbortSignal, retried = false): Promise<void> {
  let res: Response;
  try {
    res = await fetch(`${API_BASE}/api${path}`, {
      method: "POST",
      headers: { ...(await authHeaders()), "content-type": "application/json", accept: "text/event-stream" },
      body: JSON.stringify(body),
      cache: "no-store",
      signal,
    });
  } catch (e) {
    if ((e as Error).name === "AbortError") throw e;
    throw new ApiError(0, "Could not reach Lingua. Check your connection and try again.");
  }
  if (res.status === 401 && supabase() && !retried) {
    // The token may have just expired: this refreshes it, or signs out and goes to the login page.
    await api("/me");
    return stream(path, body, on, signal, true);
  }
  if (!res.ok || !res.body) {
    const data = await res.json().catch(() => null);
    throw new ApiError(res.status, messageFor(res.status, data?.error));
  }
  const reader = res.body.getReader();
  const decoder = new TextDecoder();
  let buffer = "";
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    buffer += decoder.decode(value, { stream: true });
    let cut: number;
    while ((cut = buffer.indexOf("\n\n")) >= 0) {
      const block = buffer.slice(0, cut);
      buffer = buffer.slice(cut + 2);
      const event = block.match(/^event: (.*)$/m)?.[1];
      const data = block.match(/^data: (.*)$/m)?.[1];
      if (!event || data === undefined) continue;
      try {
        on(event, JSON.parse(data));
      } catch {}
    }
  }
}

/** Call the API as the signed-in learner. */
export async function api<T>(path: string, body?: unknown, retried = false): Promise<T> {
  const headers = await authHeaders();
  if (body !== undefined) headers["content-type"] = "application/json";
  let res: Response;
  try {
    res = await fetch(`${API_BASE}/api${path}`, {
      method: body === undefined ? "GET" : "POST",
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      cache: "no-store",
    });
  } catch {
    throw new ApiError(0, "Could not reach Lingua. Check your connection and try again.");
  }
  if (res.status === 401 && supabase()) {
    // The token may have just expired: refresh once, then give up and sign in again.
    if (!retried) {
      const { data } = await supabase()!.auth.refreshSession();
      if (data.session) return api<T>(path, body, true);
    }
    await supabase()!.auth.signOut();
    if (typeof window !== "undefined") reloadTo("/login");
    throw new ApiError(401, "Your session has expired. Sign in again.");
  }
  const data = await res.json().catch(() => null);
  if (!res.ok) {
    throw new ApiError(res.status, messageFor(res.status, data?.error));
  }
  return data as T;
}

/** The message to show for a failed request. */
export function messageFor(status: number, fromServer?: string): string {
  if (fromServer) return fromServer;
  if (status === 502 || status === 503 || status === 504) return "Lingua's server is not answering. Try again in a moment.";
  return "Something went wrong. Please try again.";
}
