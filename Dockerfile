# syntax=docker/dockerfile:1

# ---------- Giai đoạn build ----------
FROM rust:1-bookworm AS builder
WORKDIR /app

# Build trước dependency để tận dụng cache layer
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs \
    && cargo build --release \
    && rm -rf src target/release/so_tro_online* target/release/deps/so_tro_online* target/release/.fingerprint/so_tro_online-*

# Build mã nguồn thật (templates được nhúng qua include_str!)
COPY src ./src
COPY templates ./templates
RUN cargo build --release

# ---------- Giai đoạn chạy ----------
FROM debian:bookworm-slim AS runtime

# libssl3: lettre dùng native-tls; fonts-dejavu-core: font Unicode cho PDF hóa đơn
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libssl3 fonts-dejavu-core \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home appuser

COPY --from=builder /app/target/release/so_tro_online /usr/local/bin/so_tro_online

ENV SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8080 \
    RUST_LOG=info \
    PDF_FONT_PATH=/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf

USER appuser
EXPOSE 8080
CMD ["so_tro_online"]
