FROM rust:bookworm as builder
WORKDIR /usr/src/microdot
COPY . .
RUN cargo install --path microdot

FROM debian:bookworm-slim
COPY --from=builder /usr/local/cargo/bin/microdot /usr/local/bin/microdot
WORKDIR /microdot
ENTRYPOINT [ "tail", "-f", "/dev/null" ]