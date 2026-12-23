# Same Debian release as the final image: a binary built on a newer one needs a
# newer glibc than the final image has, and doesn't start.
FROM rust:1.100-slim-bookworm@sha256:47145dcd375f5f2a29b245a79009b5a341c6001cf42e9bff5f5e5ab9f4abf16a AS builder

WORKDIR /build
COPY . .
RUN cargo build --release --locked

FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*

COPY --from=builder /build/target/release/seite /usr/local/bin/seite
# Fail the build if the binary can't start here
RUN seite --version

ENTRYPOINT ["seite"]
CMD ["mcp"]
