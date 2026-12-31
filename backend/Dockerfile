# The API and posctl in one image. deploy/compose.yaml runs it.
FROM rust:1.100.1-slim-bookworm AS build
# Same version as rust-toolchain.toml, whose extra tools a build doesn't need.
ENV RUSTUP_TOOLCHAIN=1.100.1
WORKDIR /app
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/app/target \
    cargo build --release --locked -p server -p posctl \
    && cp target/release/server target/release/posctl /usr/local/bin/

FROM debian:bookworm-slim
RUN useradd --system kopi && install -d -o kopi /photos
COPY --from=build /usr/local/bin/server /usr/local/bin/posctl /usr/local/bin/
USER kopi
ENV HOST=0.0.0.0 PORT=3001 APP_ENV=production STORAGE_KIND=folder STORAGE_FOLDER=/photos
# The server stops at once on this signal and would ignore Docker's usual one.
STOPSIGNAL SIGINT
CMD ["server"]
