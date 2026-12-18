# Production image: the Rust port of the server (app/rust). Same port (3000), health check
# (curl /healthz), data volume (/app/data, gamereleases.sqlite) and environment as the Node image,
# which stays buildable as Dockerfile.node for a rollback.
# Every build runs the Rust tests, the JS tests and the JS-vs-Rust parity harness, so CI fails
# before an image that behaves differently from the JS app ships.

FROM rust:1.99-alpine3.23@sha256:51e1b72c7f236093c084f6e3051239f033fba9e4c0c1430cc2ed479d0a3bd14c AS build
RUN apk add --no-cache musl-dev
WORKDIR /app
# The binary embeds app/public and the mail icons
COPY public ./public
COPY src/mail/no-cover.png src/mail/platforms.png ./src/mail/
COPY rust/Cargo.toml rust/Cargo.lock ./rust/
COPY rust/src ./rust/src
COPY rust/tests ./rust/tests
WORKDIR /app/rust
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    cargo test --release --locked \
 && cargo build --release --locked \
 && cp target/release/gamereleases /usr/local/bin/gamereleases

# JS tests plus the parity harness: the original app and the Rust binary against the same fixture
FROM node:24.24.0-alpine@sha256:deb5d6677935319519001805859a80efb24b45a7e9e291f574809f3b938eba6f AS test
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --omit=dev
COPY . .
COPY --from=build /usr/local/bin/gamereleases /app/rust/target/release/gamereleases
RUN npm test && node rust/parity/run.mjs && touch /tmp/tests-passed

FROM alpine:3.23@sha256:469c9ea410b9215eaee7976ba6c0639039b444be8e5d638f7abbada189971eb2 AS runtime
RUN apk add --no-cache ca-certificates curl su-exec \
 && addgroup -S -g 1000 app && adduser -S -D -H -u 1000 -G app -h /app app \
 && mkdir -p /app/data && chown app:app /app/data
COPY --from=test /tmp/tests-passed /tmp/tests-passed
COPY --from=build /usr/local/bin/gamereleases /usr/local/bin/gamereleases
COPY rust/docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh
WORKDIR /app
ENV DATA_DIR=/app/data
EXPOSE 3000
VOLUME /app/data
ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
CMD ["gamereleases"]
