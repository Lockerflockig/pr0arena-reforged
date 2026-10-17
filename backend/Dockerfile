# syntax=docker/dockerfile:1
# Arena-Server: Build mit Rust, Laufzeit in distroless (kein Shell, kein Paketmanager, non-root).

FROM rust:1-slim-bookworm@sha256:2c3a22f0a5533ea2dd5a16627bc841228151faa2d4de2644ac9987e4a2f1f2fa AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
# Quellen „jetzt geändert“ markieren: cargo entscheidet nach Zeitstempeln, ob neu kompiliert wird –
# mit dem gecachten target/ blieb sonst ab und zu das alte Programm drin. Abhängigkeiten bleiben gecacht.
RUN --mount=type=cache,id=cargo-registry,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=backend-target,target=/src/target \
    find src -type f -exec touch {} + \
    && cargo build --release --locked \
    && cp target/release/pr0_arena /pr0_arena \
    && mkdir -p /data-empty

FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
WORKDIR /app
COPY --from=build /pr0_arena /app/pr0_arena
COPY settings.toml /app/settings.toml
# Datenordner (Dev-Panel-Einstellungen). Gehört nonroot, damit ein neues Volume hier beschreibbar ist.
COPY --from=build --chown=nonroot:nonroot /data-empty /data

# Nur nicht geheime Standardwerte. Secrets kommen als Dateien (Docker/Swarm Secrets).
ENV HOST=0.0.0.0 \
    PORT=8080 \
    RUST_LOG=info \
    SETTINGS_FILE=/app/settings.toml \
    PR0DATA_API_KEY_FILE=/run/secrets/pr0data_api_key \
    JWT_SECRET_FILE=/run/secrets/jwt_secret \
    ADMIN_TOKEN_FILE=/run/secrets/admin_token

EXPOSE 8080
USER nonroot
HEALTHCHECK --interval=15s --timeout=5s --start-period=10s --retries=3 CMD ["/app/pr0_arena", "healthcheck"]
ENTRYPOINT ["/app/pr0_arena"]
