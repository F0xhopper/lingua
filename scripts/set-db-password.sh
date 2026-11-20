#!/bin/sh
# Put the Supabase database password everywhere Lingua needs it, in one go:
# the hosted API on Fly.io, the deploy pipeline on GitHub, and .env.cloud on this machine.
# You type the password once; it is not shown, and it is not written anywhere else.
set -e
cd "$(dirname "$0")/.."
printf "Database password: "
stty -echo; read -r PW; stty echo; echo
[ -n "$PW" ] || { echo "No password entered." >&2; exit 1; }
# Symbols in a connection string must be percent-encoded.
ENC=$(PW="$PW" python3 -c 'import os,urllib.parse; print(urllib.parse.quote(os.environ["PW"], safe=""))')
URL="postgresql://postgres.vsujefqpvnxjwlnjxxra:${ENC}@aws-1-eu-west-1.pooler.supabase.com:5432/postgres"
echo "1/3 Fly.io (the API restarts with it)…"
fly secrets set -a lingua-tutor-api DATABASE_URL="$URL" >/dev/null
echo "2/3 GitHub (the deploy pipeline)…"
printf "%s" "$PW" | gh secret set SUPABASE_DB_PASSWORD
echo "3/3 .env.cloud (running locally with the hosted account)…"
if [ -f .env.cloud ]; then
  URL="$URL" python3 - <<'PY'
import os, re
p = ".env.cloud"
with open(p) as f:
    s = f.read()
s = re.sub(r"(?m)^DATABASE_URL=.*$", lambda m: "DATABASE_URL=" + os.environ["URL"], s)
with open(p, "w") as f:
    f.write(s)
PY
fi
echo "Done."
