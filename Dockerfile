FROM lukemathwalker/cargo-chef:latest-rust-1.83-bookworm AS chef
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json


FROM chef AS builder
ARG BIN_NAME

COPY --from=planner /app/recipe.json recipe.json

RUN cargo chef cook --release --recipe-path recipe.json


COPY . .
RUN cargo build --release --bin ${BIN_NAME}


FROM debian:bookworm-slim AS runtime
ARG BIN_NAME
WORKDIR /usr/local/bin

RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates && \
    rm -rf /var/lib/apt/lists/*

# Copy only the requested binary
COPY --from=builder /app/target/release/${BIN_NAME} ./app

RUN useradd -m appuser
USER appuser

CMD ["./app"]
