# Stage 1: Build React + Tiptap frontend
FROM node:22-slim AS frontend-builder
WORKDIR /app/frontend
COPY frontend/package*.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

# Stage 2: Build optimized release Rust server (100% pure-Rust deps, no native C DB libs)
FROM rust:1-slim AS backend-builder
WORKDIR /app/backend
COPY backend/Cargo.toml backend/Cargo.lock* ./
COPY backend/src ./src
RUN cargo build --release

# Stage 3: Minimal runtime image
FROM debian:bookworm-slim AS runtime
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=backend-builder /app/backend/target/release/ajaia-docs-server /app/ajaia-docs-server
COPY --from=frontend-builder /app/frontend/dist /app/static

ENV PORT=3001
ENV DATA_DIR=/app/data
ENV STATIC_DIR=/app/static
ENV RUST_LOG=ajaia_docs_server=info,tower_http=info

EXPOSE 3001
VOLUME ["/app/data"]

CMD ["/app/ajaia-docs-server"]
