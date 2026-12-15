# syntax=docker/dockerfile:1

# ---- frontend build ----
FROM oven/bun:1 AS ui
WORKDIR /ui
COPY frontend/package.json frontend/bun.lock ./
RUN bun install --frozen-lockfile
COPY frontend/ .
RUN bun run build

# ---- backend build (with embedded UI) ----
FROM rust:1.100-slim AS builder
WORKDIR /app

# sqlx's bundled SQLite needs a C compiler; the slim image ships without one.
RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential pkg-config \
    && rm -rf /var/lib/apt/lists/*

# Cache dependency compilation: build with a dummy main, then the real source.
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir -p src && echo 'fn main() {}' > src/main.rs \
    && cargo build --release \
    && rm -rf src

COPY backend/src ./src
COPY backend/migrations ./migrations
COPY --from=ui /ui/dist ./static
RUN touch src/main.rs && cargo build --release --features embed-ui

# ---- whisper.cpp (optional, target runtime-whisper) ----
FROM debian:trixie-slim AS whisper
ARG WHISPER_VERSION=v1.9.6
ARG WHISPER_MODEL=ggml-base.en.bin
# Checksum for ggml-base.en.bin; update it if WHISPER_MODEL is overridden.
ARG WHISPER_MODEL_SHA256=a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        build-essential ca-certificates cmake curl git \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src
RUN git clone --depth 1 --branch "$WHISPER_VERSION" \
        https://github.com/ggml-org/whisper.cpp.git .
RUN cmake -B build -S . \
        -DCMAKE_BUILD_TYPE=Release \
        -DBUILD_SHARED_LIBS=OFF \
        -DWHISPER_BUILD_TESTS=OFF \
        -DWHISPER_BUILD_SERVER=OFF \
    && cmake --build build --config Release -j"$(nproc)" --target whisper-cli

RUN mkdir -p /opt/whisper \
    && cp build/bin/whisper-cli /opt/whisper/whisper-cli \
    && curl -fsSL -o "/opt/whisper/${WHISPER_MODEL}" \
        "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/${WHISPER_MODEL}" \
    && echo "${WHISPER_MODEL_SHA256}  /opt/whisper/${WHISPER_MODEL}" | sha256sum -c -

# ---- runtime ----
# Match the builder's Debian release (rust:1.100-slim is trixie) so the binary's
# glibc requirement is satisfied.
FROM debian:trixie-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl libgomp1 libstdc++6 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home app \
    && mkdir -p /data \
    && chown app:app /data

COPY --from=builder /app/target/release/editors_desk_backend /usr/local/bin/backend

USER app
ENV HOST=0.0.0.0 \
    PORT=8080 \
    EDITORS_DESK_DATA_DIR=/data
EXPOSE 8080
VOLUME ["/data"]

HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/api/health || exit 1

CMD ["backend"]

# ---- runtime with bundled local Whisper (target runtime-whisper) ----
FROM runtime AS runtime-whisper
COPY --from=whisper /opt/whisper /opt/whisper
ENV WHISPER_BIN=/opt/whisper/whisper-cli \
    WHISPER_MODEL=/opt/whisper/ggml-base.en.bin
