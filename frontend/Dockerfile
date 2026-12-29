# syntax=docker/dockerfile:1
# Frontend: Vite-Build, ausgeliefert von nginx (non-root). nginx leitet /ws an das Backend weiter
# → Frontend und Backend auf derselben Origin, kein CORS nötig.

FROM node:22-alpine@sha256:0a7108bf6c7bf5de370ffb1a3ed6be93d405b43ff159f681a8d18c0e2bc2e402 AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci
COPY . .
RUN npm run build-only

FROM nginxinc/nginx-unprivileged:1-alpine@sha256:378d0c32f6562f7fd9629170797f57d2b953aa09be983b3daaf4809bb039ca00
COPY nginx.conf.template /etc/nginx/templates/default.conf.template
COPY --from=build /app/dist /usr/share/nginx/html
# Wohin /ws weitergeleitet wird (Service-Name im Docker-Netz)
# LOGIN_URL: wohin „Mit pr0data anmelden“ führt (leer = Knopf aus); OWN_LOGIN=1: Name + Passwort, auch am Backend setzen (beides in /config.js)
# WS_CONN_LIMIT / WS_CONN_RATE: offene WebSockets je IP / neue Verbindungen je IP (Schutz vor Fluten)
ENV BACKEND_URL=http://backend:8080 \
    LOGIN_URL=https://tcg.pr0data.com \
    OWN_LOGIN=0 \
    WS_CONN_LIMIT=50 \
    WS_CONN_RATE=60r/m
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s CMD wget -qO- http://127.0.0.1:8080/healthz || exit 1
