# Turtle as a container image: the web app and the server are built here, and
# the image that runs holds only the binary, which embeds the web app and the
# PDF fonts. Build it from the repository root with `docker build .`.

FROM docker.io/library/node:24-bookworm-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
# The operation types are committed and checked by scripts/check.sh, so the
# bundle is built without generating them, which would need the server.
RUN npx vite build --logLevel warn

FROM docker.io/library/rust:1.100-slim-bookworm AS server
# How the build names its Release (see server/build.rs): `image.yml` passes
# the commit, and `true` for the image of a tag. Without them it is X.Y.Z+dev.
ARG TURTLE_COMMIT=
ARG TURTLE_RELEASE_BUILD=false
WORKDIR /src/server
COPY server/ ./
COPY --from=web /src/web/dist /src/web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/server/target \
    cargo build --release --locked \
    && cp target/release/turtle /turtle
# The data directory, owned by the user Turtle runs as, so a fresh named
# volume takes that owner.
RUN mkdir /data

# Debian with only what Turtle runs: the C runtime, and `git` with the web's
# root certificates, which a Backup Target's run calls (#229). No build tools,
# and the user `nonroot` with the uid and gid the distroless image had, so
# data volumes written by earlier images keep their owner.
FROM docker.io/library/debian:bookworm-slim
RUN apt-get update \
    && apt-get install --yes --no-install-recommends git ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 65532 nonroot \
    && useradd --uid 65532 --gid 65532 --no-create-home --home-dir /home/nonroot --shell /usr/sbin/nologin nonroot
COPY --from=server /turtle /usr/local/bin/turtle
COPY --from=server --chown=nonroot:nonroot /data /data
ENV TURTLE_DATA=/data \
    TURTLE_HOST=0.0.0.0 \
    TURTLE_PORT=4100
VOLUME /data
EXPOSE 4100
USER nonroot
# The image has no curl, so Turtle asks itself: `turtle health`
# calls /healthz on TURTLE_HOST and TURTLE_PORT (docs/settings.md).
HEALTHCHECK --interval=30s --timeout=10s --start-period=30s --retries=3 \
    CMD ["/usr/local/bin/turtle", "health"]
ENTRYPOINT ["/usr/local/bin/turtle"]
