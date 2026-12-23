FROM rust:1.85-bookworm AS builder
WORKDIR /app
ARG BIN_NAME

COPY . .
RUN cargo build --release --bin ${BIN_NAME}

FROM debian:bookworm-slim AS runtime
ARG BIN_NAME
WORKDIR /app

RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates && \
    rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/${BIN_NAME} /usr/local/bin/app
COPY --from=builder /app/migrations ./migrations

RUN useradd -m appuser
USER appuser

CMD ["app"]
