# syntax=docker/dockerfile:1
FROM node:26-trixie-slim AS web
WORKDIR /web
RUN npm install -g pnpm@12.29.0
COPY web/package.json web/pnpm-lock.yaml web/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm build

# aws-lc (rustls' crypto) needs cmake and a C compiler.
FROM rust:1-trixie AS server
RUN apt-get update && apt-get install -y --no-install-recommends cmake clang && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY migrations migrations
COPY deploy/release-key.pem deploy/release-key.pem
COPY --from=web /web/dist web/dist
RUN cargo build --release --locked && mkdir /data

FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=server /src/target/release/hato /hato
# A new named volume copies this directory's owner, so the nonroot user can write the database.
COPY --from=server --chown=nonroot:nonroot /data /data
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["/hato"]
CMD ["serve"]
