# Built from the root of the repository, after horde/vendor.sh: see deploy/docker-compose.yml.
FROM rust:1.98-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src/horde
COPY rules ../rules
COPY horde .
# The sources are in vendor/: nothing is fetched.
RUN cat vendor/config.toml >> .cargo/config.toml && cargo build --release --locked --offline

FROM alpine:3.20
# The same user as the API and the engine: the socket is theirs, and nobody else's.
RUN adduser -D -H -u 10001 appuser && install -d -o appuser -m 700 /run/engine
COPY --from=build /src/horde/target/release/horde /horde
USER appuser
ENTRYPOINT ["/horde"]
