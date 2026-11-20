import type { NextConfig } from "next";

// The Rust API. In development it runs beside this app; in production set API_URL to
// where it is deployed, or NEXT_PUBLIC_API_URL to have browsers call it directly.
const api = (process.env.API_URL ?? "http://127.0.0.1:8787").replace(/\/$/, "");

const nextConfig: NextConfig = {
  cacheComponents: true,
  partialPrefetching: true,
  poweredByHeader: false,
  turbopack: {
    rules: {
      "*.css": {
        loaders: ["@tailwindcss/turbopack"],
        as: "*.css",
      },
    },
  },
  experimental: {
    // Grading a translation can take a while; do not cut the proxied request short.
    proxyTimeout: 180_000,
  },
  // Drill and Compose are now sections of Practise; old links and bookmarks still arrive.
  async redirects() {
    return [
      { source: "/drill", destination: "/practise#drill", permanent: false },
      { source: "/compose", destination: "/practise#generate", permanent: false },
    ];
  },
  async rewrites() {
    return [{ source: "/api/:path*", destination: `${api}/api/:path*` }];
  },
  async headers() {
    const headers = [
      { key: "X-Content-Type-Options", value: "nosniff" },
      { key: "X-Frame-Options", value: "DENY" },
      { key: "Referrer-Policy", value: "strict-origin-when-cross-origin" },
      { key: "Permissions-Policy", value: "camera=(), microphone=(), geolocation=()" },
    ];
    // In production: browsers must use HTTPS, and the page may only load its own code and
    // talk to its own API and the Supabase project. (Development needs looser rules for reloading.)
    if (process.env.NODE_ENV === "production") {
      const supabase = (process.env.NEXT_PUBLIC_SUPABASE_URL ?? "").replace(/\/$/, "");
      const directApi = (process.env.NEXT_PUBLIC_API_URL ?? "").replace(/\/$/, "");
      const connect = ["'self'", supabase, supabase.replace(/^http/, "ws"), directApi].filter(Boolean).join(" ");
      headers.push(
        { key: "Strict-Transport-Security", value: "max-age=31536000; includeSubDomains" },
        {
          key: "Content-Security-Policy",
          value: [
            "default-src 'self'",
            "script-src 'self' 'unsafe-inline'",
            "style-src 'self' 'unsafe-inline'",
            "img-src 'self' data:",
            "font-src 'self'",
            `connect-src ${connect}`,
            "frame-ancestors 'none'",
            "base-uri 'self'",
            "form-action 'self'",
            "object-src 'none'",
          ].join("; "),
        },
      );
    }
    return [{ source: "/:path*", headers }];
  },
};

export default nextConfig;
