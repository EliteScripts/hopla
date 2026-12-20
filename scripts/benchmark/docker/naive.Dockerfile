# Base of the Docker CI benchmark: the common single-stage Rust Dockerfile.
# Any source change invalidates COPY, so every dependency is rebuilt.
FROM rust:1.100.0-trixie@sha256:e84068000361bf3d4a5ba2b7647f62893528b1eb9f847d7a23b493f5ce8ea254
WORKDIR /app
COPY . .
RUN cargo build --release --locked
