# Production image: the Rust server (app/rust) with the browser code of app/public compiled in.
# Port 3000, health check (curl /healthz), data volume (/app/data, gamereleases.sqlite) and
# environment as before. The build runs the Rust tests (including tests/golden.rs, the recorded
# behaviour of the former JS server) and the browser tests; the final image has no Node.js.

FROM rust:1.100-alpine3.23@sha256:3157e5819a3f58357087727fe303b55d8a135258d965fc99ad6060f33dd870c3 AS build
RUN apk add --no-cache musl-dev
WORKDIR /app
COPY public ./public
COPY rust/Cargo.toml rust/Cargo.lock ./rust/
COPY rust/assets ./rust/assets
COPY rust/src ./rust/src
COPY rust/tests ./rust/tests
WORKDIR /app/rust
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    cargo test --release --locked \
 && cargo build --release --locked \
 && cp target/release/gamereleases /usr/local/bin/gamereleases

# Browser code tests (public/app.js), build only
FROM node:24.24.0-alpine@sha256:deb5d6677935319519001805859a80efb24b45a7e9e291f574809f3b938eba6f AS test
WORKDIR /app
COPY package.json ./
COPY public ./public
COPY test ./test
COPY --from=build /usr/local/bin/gamereleases /tmp/rust-tests-passed
RUN npm test && touch /tmp/tests-passed

FROM alpine:3.25@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e AS runtime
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
