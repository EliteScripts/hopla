FROM rust:1.100.0-slim-trixie AS builder
WORKDIR /app
COPY . .
RUN cargo build --release --bin docker-chef

FROM debian:trixie-slim
COPY --from=builder /app/target/release/docker-chef /usr/local/bin/docker-chef
CMD ["docker-chef"]
