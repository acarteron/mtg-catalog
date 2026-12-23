# syntax=docker/dockerfile:1
# The web app, and the proxy that serves it. The Caddyfile is mounted by deploy/docker-compose.yml.

FROM node:26-alpine AS build
WORKDIR /src
ENV EXPO_NO_TELEMETRY=1 CI=1
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY . .
RUN npm run build:web

FROM caddy:2
COPY --from=build /src/dist /srv
