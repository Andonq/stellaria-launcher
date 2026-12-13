# Multi-stage Dockerfile for Stellaria Backend (Linux VPS)
# Builds the standalone Rust backend (with embedded /admin UI) into a minimal Debian image.

FROM rust:1.85-bookworm AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY backend-rs ./backend-rs
COPY launcher-rs/Cargo.toml ./launcher-rs/Cargo.toml

# Build only stellaria-backend in release mode
RUN mkdir -p launcher-rs/src && echo "fn main() {}" > launcher-rs/src/main.rs \
    && cargo build --release -p stellaria-backend

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /app/target/release/stellaria-backend /usr/local/bin/stellaria-backend

VOLUME ["/data"]
ENV STELLARIA_HOST=0.0.0.0
ENV STELLARIA_PORT=8765
ENV STELLARIA_SERVER_DATA_DIR=/data

EXPOSE 8765
CMD ["stellaria-backend"]
