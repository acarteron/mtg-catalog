# syntax=docker/dockerfile:1

FROM rust:1.98-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p mtg-service

FROM alpine:3.20
# The same user as the API: the socket is theirs, and nobody else's.
RUN adduser -D -H -u 10001 appuser && install -d -o appuser -m 700 /run/engine
COPY --from=build /src/target/release/engine /engine
USER appuser
ENTRYPOINT ["/engine"]
