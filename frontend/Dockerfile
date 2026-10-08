# syntax=docker/dockerfile:1
# Frontend: Vite-Build, ausgeliefert von nginx (non-root). nginx leitet /ws an das Backend weiter
# → Frontend und Backend auf derselben Origin, kein CORS nötig.

FROM node:22-alpine AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci
COPY . .
RUN npm run build-only

FROM nginxinc/nginx-unprivileged:1-alpine
COPY nginx.conf.template /etc/nginx/templates/default.conf.template
COPY --from=build /app/dist /usr/share/nginx/html
# Wohin /ws weitergeleitet wird (Service-Name im Docker-Netz)
# LOGIN_URL: wohin „Anmelden“ führt (wird als /config.js ausgeliefert)
ENV BACKEND_URL=http://backend:8080 \
    LOGIN_URL=https://tcg.pr0data.com
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s CMD wget -qO- http://127.0.0.1:8080/healthz || exit 1
