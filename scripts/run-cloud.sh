#!/bin/sh
# Run Lingua on this machine with the hosted account: sign in with Google, and read and
# write the Supabase database. Settings come from .env.cloud (not committed).
# Stop any other local Lingua servers first (ports 8787 and 3000).
set -e
cd "$(dirname "$0")/.."
[ -f .env.cloud ] || { echo "Create .env.cloud first (see README, 'Local with the hosted account')." >&2; exit 1; }
if grep -q "YOUR_PASSWORD" .env.cloud; then
  echo "Put the database password into DATABASE_URL in .env.cloud first." >&2; exit 1
fi
set -a; . ./.env.cloud; set +a
# Your Anthropic key, if one is in the local config, is used as usual.
cargo build
HOST=127.0.0.1 ./target/debug/lingua serve --port 8787 &
API=$!
trap 'kill $API 2>/dev/null' EXIT INT TERM
cd web
NEXT_PUBLIC_SUPABASE_URL="$SUPABASE_URL" \
NEXT_PUBLIC_SUPABASE_PUBLISHABLE_KEY="sb_publishable_16vl3h6-j_-o0B8rLvqngg_u1i7oMiT" \
NEXT_PUBLIC_AUTH_PROVIDERS=google \
pnpm dev
