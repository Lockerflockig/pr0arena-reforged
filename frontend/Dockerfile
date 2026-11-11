# syntax=docker/dockerfile:1
# Frontend: Vite-Build, ausgeliefert von nginx (non-root). nginx leitet /ws an das Backend weiter
# → Frontend und Backend auf derselben Origin, kein CORS nötig.

FROM node:26-alpine@sha256:8996bb5821d62a8fd9bb27c1cb07462f3fdce6e47d640c6a881ead0b064ce216 AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci
COPY . .
RUN npm run build-only

FROM nginxinc/nginx-unprivileged:1-alpine@sha256:b5047b9b76845eac124358373c6852377c52e4b05834a47647e955dd91cb8f1e
COPY nginx.conf.template /etc/nginx/templates/default.conf.template
COPY --from=build /app/dist /usr/share/nginx/html
# Wohin /ws weitergeleitet wird (Service-Name im Docker-Netz)
# LOGIN_URL: wohin „Mit pr0data anmelden“ führt (leer = Knopf aus); OWN_LOGIN=1: Name + Passwort (beides in /config.js)
# WS_CONN_LIMIT / WS_CONN_RATE: offene WebSockets je IP / neue Verbindungen je IP (Schutz vor Fluten)
ENV BACKEND_URL=http://backend:8080 \
    LOGIN_URL=https://tcg.pr0data.com \
    OWN_LOGIN=1 \
    WS_CONN_LIMIT=50 \
    WS_CONN_RATE=60r/m
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s CMD wget -qO- http://127.0.0.1:8080/healthz || exit 1
