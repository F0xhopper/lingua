# The Lingua API. Builds the binary and the sentence database, then ships both in a small image.
#
#   docker build -t lingua-api .
#   docker run --env-file .env -p 8080:8080 lingua-api

FROM rust:1-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked
# Downloads the treebank, the reference translation and the glosses (about 35 MB) and builds corpus.db.
RUN LINGUA_DATA=/data ./target/release/lingua build-corpus

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libssl3 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/lingua /usr/local/bin/lingua
COPY --from=build /data/corpus.db /data/corpus.db
# The Supabase project's CA certificate (Database settings > SSL configuration > Download
# certificate), saved in the repository as supabase/supabase-ca.crt. It is a public
# certificate, not a secret. The bracket makes the copy optional, so the image still
# builds without it.
COPY supabase/supabase-ca.cr[t] /etc/lingua/
ENV LINGUA_CORPUS=/data/corpus.db \
    PORT=8080
USER nobody
EXPOSE 8080
CMD ["lingua", "serve"]
