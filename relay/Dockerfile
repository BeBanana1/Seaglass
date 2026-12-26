# Jam relay (gitea#25). Build context: the repository root (the guest page
# comes from src-tauri/src/jam/page/). See relay/README.md.
FROM rust:1-bookworm AS build
# Commit the image is built from, reported by `GET /version` (#217); passed by
# docker-compose.yml.
ARG RELAY_GIT_SHA=
ENV RELAY_GIT_SHA=$RELAY_GIT_SHA
WORKDIR /src
COPY relay/ relay/
COPY src-tauri/src/jam/page/ src-tauri/src/jam/page/
RUN cd relay && cargo build --release --locked

FROM debian:bookworm-slim
RUN useradd --system --no-create-home --shell /usr/sbin/nologin relay
COPY --from=build /src/relay/target/release/seaglass-relay /usr/local/bin/seaglass-relay
USER relay
ENV RELAY_BIND=0.0.0.0:8080 \
    RELAY_TRUST_PROXY=1
# Large buffers go back to the system as soon as they are freed. By default, glibc raises its
# threshold with the sizes it sees and keeps them, in up to 8 arenas per core.
ENV MALLOC_ARENA_MAX=2 \
    MALLOC_MMAP_THRESHOLD_=131072 \
    MALLOC_TRIM_THRESHOLD_=131072
EXPOSE 8080
CMD ["seaglass-relay"]
