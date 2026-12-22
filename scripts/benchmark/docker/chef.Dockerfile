# Recipe of the Docker CI benchmark: naive.Dockerfile after `hopla apply rust-docker-cargo-chef`
# (a unit test keeps them in step). Dependencies are cooked in
# their own layer, keyed by recipe.json, so a source change reuses them from the layer cache.
FROM rust:1.100.0-trixie@sha256:e84068000361bf3d4a5ba2b7647f62893528b1eb9f847d7a23b493f5ce8ea254 AS chef
RUN cargo install --locked cargo-chef --version 0.1.78
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --locked --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked
