# --- ESTÁGIO 1: Compilação (Builder) ---
FROM rust:slim AS builder

WORKDIR /app

# Copia os arquivos de dependências primeiro para aproveitar o cache do Docker
COPY Cargo.toml Cargo.lock* ./

# Cria um main.rs falso só para baixar e compilar as bibliotecas externas
RUN mkdir src && echo "fn main() {}" > src/main.rs
RUN cargo build --release
RUN rm -rf src

# Agora copia o código real e compila apenas o seu binário
COPY src ./src
RUN touch src/main.rs && cargo build --release

# --- ESTÁGIO 2: Imagem Final (Runtime) ---
FROM debian:bookworm-slim

# Instala apenas os certificados raiz para o Gateway conseguir fazer chamadas HTTPS
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Copia somente o binário compilado do estágio anterior
COPY --from=builder /app/target/release/rust-gateway /usr/local/bin/rust-gateway

EXPOSE 3000

CMD ["rust-gateway"]