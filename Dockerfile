FROM node:24-alpine AS console
WORKDIR /build/frontend
RUN npm install -g pnpm@10.30.3
COPY frontend/package.json frontend/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY frontend/index.html frontend/tsconfig.json frontend/vite.config.ts ./
COPY frontend/src/ ./src/
COPY frontend/public/ ./public/
RUN pnpm build

FROM rust:1-alpine AS dependencies
RUN apk add --no-cache gcc musl-dev
WORKDIR /build/backend
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/migration/Cargo.toml ./migration/
RUN mkdir -p src migration/src \
    && echo 'fn main() {}' > src/main.rs \
    && touch migration/src/lib.rs \
    && cargo build --release --locked --bin routir \
    && cargo clean --release -p routir -p routir-migration

FROM dependencies AS backend
COPY backend/migration/src/ ./migration/src/
COPY backend/src/ ./src/
COPY --from=console /build/frontend/dist/ ./console-dist/
RUN cargo build --release --locked --bin routir

FROM alpine:3.23
RUN apk add --no-cache ca-certificates && mkdir /data && chown 10001:10001 /data
COPY --from=backend /build/backend/target/release/routir /usr/local/bin/routir
WORKDIR /data
USER 10001:10001
ENV BIND_ADDR=0.0.0.0:3000
EXPOSE 3000
ENTRYPOINT ["/usr/local/bin/routir"]
