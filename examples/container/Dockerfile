# An image for `cargo riir gate --container riir-gate`: cargo, clippy, git, and what the original needs.
#   docker build -t riir-gate examples/container
FROM rust:1-slim
RUN rustup component add clippy \
    && apt-get update \
    && apt-get install -y --no-install-recommends git python3 \
    && rm -rf /var/lib/apt/lists/*
