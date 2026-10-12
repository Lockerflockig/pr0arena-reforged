# syntax=docker/dockerfile:1
# Dummy-pr0data – NUR für lokale Entwicklung, nie in Produktion deployen.

FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock* ./
COPY seed.sql cards.json admin.html admin_login.html ./
COPY src ./src
RUN --mount=type=cache,id=cargo-registry,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=devapi-target,target=/src/target \
    cargo build --release && cp target/release/pr0arena_devapi /devapi

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /devapi /devapi
ENV PORT=8090
EXPOSE 8090
USER nonroot
ENTRYPOINT ["/devapi"]
