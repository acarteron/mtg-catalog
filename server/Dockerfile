# syntax=docker/dockerfile:1

FROM golang:1.27.5-alpine AS build
WORKDIR /src

COPY go.mod go.sum ./
RUN go mod download

COPY . .
RUN CGO_ENABLED=0 GOOS=linux go build -trimpath -ldflags='-s -w' -o /out/api ./cmd/api

FROM alpine:3.20
RUN adduser -D -H -u 10001 appuser \
    && apk add --no-cache ca-certificates wget \
    && install -d -o appuser -m 700 /run/engine
WORKDIR /
COPY --from=build /out/api /api
EXPOSE 8080
USER appuser
ENTRYPOINT ["/api"]
