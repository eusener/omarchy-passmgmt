# Imagem do omapasswd-server. Compile a partir da raiz do repositório:
#   docker build -f deploy/Dockerfile -t omapasswd-server .
# Compilar pede cerca de 1,5 GB de memória livre. Numa máquina pequena, use
#   --build-arg CARGO_BUILD_JOBS=1   (cerca de 1 GB, e bem mais lento)
# O tests/server-image.sh confere a imagem pronta.

# A mesma versão do rust-toolchain.toml, que fica fora do build (.dockerignore).
FROM rust:1.99.1-bookworm AS build
WORKDIR /src
COPY . .
ARG CARGO_BUILD_JOBS
# Vazio, o cargo usa todos os núcleos. Sem símbolos só aqui: o perfil release
# também é do app e do Android.
RUN if [ -z "${CARGO_BUILD_JOBS:-}" ]; then unset CARGO_BUILD_JOBS; fi; \
    CARGO_PROFILE_RELEASE_STRIP=symbols cargo build --release --locked -p omapasswd-server

# Só o sistema base e o binário: o servidor não usa OpenSSL nem os certificados
# raiz do sistema.
FROM debian:bookworm-slim
LABEL org.opencontainers.image.source=https://github.com/eusener/omarchy-passmgmt
RUN useradd --system --uid 10001 --home /data omapasswd \
    && mkdir -p /data && chown omapasswd /data
COPY --from=build /src/target/release/omapasswd-server /usr/local/bin/omapasswd-server
USER omapasswd
WORKDIR /data
ENV BIND=0.0.0.0:8080
EXPOSE 8080
CMD ["omapasswd-server", "serve"]
