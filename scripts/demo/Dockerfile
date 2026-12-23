# Records assets/demo.gif. Run scripts/demo/record.sh, which feeds this the committed tree.
# Stage 1 builds cargo-riir and the two wordfreq ports from that tree.
FROM rust:1-trixie AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked \
 && cd examples/wordfreq && cargo build --release --locked \
 && mkdir -p /pack/wordfreq/target/release \
 && cp -r legacy tests riir.toml /pack/wordfreq/ \
 && cp target/release/wordfreq target/release/wordfreq-naive /pack/wordfreq/target/release/

# Stage 2 is vhs (same Debian release as stage 1, so the binaries run), with what the demo prints:
# Python for the original program, and fonts for the crab, the rocket and 錆.
FROM ghcr.io/charmbracelet/vhs
RUN apt-get update \
 && apt-get install -y --no-install-recommends python3 fonts-noto-color-emoji fonts-noto-cjk \
 && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/cargo-riir /usr/local/bin/cargo-riir
# `cargo riir ...` is cargo-riir called with `riir ...`: a stand-in for cargo keeps the demo to the real command.
RUN printf '#!/bin/sh\nexec cargo-riir "$@"\n' > /usr/local/bin/cargo && chmod +x /usr/local/bin/cargo
COPY --from=build /pack/wordfreq /demo/wordfreq
COPY scripts/demo/demo.tape /demo/demo.tape
WORKDIR /demo
