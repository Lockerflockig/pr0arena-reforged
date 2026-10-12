# syntax=docker/dockerfile:1
# Arena-Server: Build mit Rust, Laufzeit in distroless (kein Shell, kein Paketmanager, non-root).

FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN --mount=type=cache,id=cargo-registry,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=backend-target,target=/src/target \
    cargo build --release --locked && cp target/release/pr0_arena /pr0_arena     && mkdir -p /data-empty

FROM gcr.io/distroless/cc-debian12:nonroot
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
