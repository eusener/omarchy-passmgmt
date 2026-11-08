# Imagem do omapasswd-server. Compile a partir da raiz do repositório:
#   docker build -f deploy/Dockerfile -t omapasswd-server .
FROM rust:1.99.1-bookworm AS build
WORKDIR /src
COPY . .
# O segundo fator (webauthn-rs) usa o OpenSSL do sistema.
RUN apt-get update && apt-get install -y --no-install-recommends libssl-dev pkg-config && rm -rf /var/lib/apt/lists/*
RUN cargo build --release --locked -p omapasswd-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home /data omapasswd \
    && mkdir -p /data && chown omapasswd /data
COPY --from=build /src/target/release/omapasswd-server /usr/local/bin/omapasswd-server
USER omapasswd
WORKDIR /data
ENV BIND=0.0.0.0:8080
EXPOSE 8080
CMD ["omapasswd-server", "serve"]
