FROM rust:1.88-slim

RUN apt-get update -qq \
    && apt-get install -y --no-install-recommends \
        build-essential ca-certificates clang libpq-dev libssl-dev pkg-config \
    && rm -rf /var/lib/apt/lists/*

RUN rustup component add clippy rustfmt

WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY .rust-toolchain.toml ./
COPY . .

RUN cargo fetch --locked

CMD ["cargo", "run", "--locked"]
