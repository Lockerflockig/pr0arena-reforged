# syntax=docker/dockerfile:1
# Dummy-pr0data – NUR für lokale Entwicklung, nie in Produktion deployen.

FROM rust:1-slim-bookworm@sha256:2c3a22f0a5533ea2dd5a16627bc841228151faa2d4de2644ac9987e4a2f1f2fa AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock* ./
COPY seed.sql cards.json admin.html admin_login.html ./
COPY src ./src
RUN --mount=type=cache,id=cargo-registry,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=devapi-target,target=/src/target \
    cargo build --release && cp target/release/pr0arena_devapi /devapi

FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
COPY --from=build /devapi /devapi
ENV PORT=8090
EXPOSE 8090
USER nonroot
ENTRYPOINT ["/devapi"]
