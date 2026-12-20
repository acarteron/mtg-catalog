# syntax=docker/dockerfile:1

FROM golang:1.27.5-alpine AS build
WORKDIR /src

COPY go.mod ./
# COPY go.sum ./  # uncomment when dependencies exist
RUN go mod download || true

COPY . .
RUN CGO_ENABLED=0 GOOS=linux go build -trimpath -ldflags='-s -w' -o /out/api ./cmd/api

FROM alpine:3.20
RUN adduser -D -H -u 10001 appuser \
    && apk add --no-cache ca-certificates wget
WORKDIR /
COPY --from=build /out/api /api
EXPOSE 8080
USER appuser
ENTRYPOINT ["/api"]
