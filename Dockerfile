# SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
# SPDX-License-Identifier: AGPL-3.0-only

FROM alpine:latest

RUN apk add --no-cache \
    ca-certificates \
    openssh-client \
    curl \
    sqlite \
    tini

WORKDIR /app

# Copy pre-compiled backend engine binary and configuration
COPY target/release/backend-engine /usr/local/bin/backend-engine
COPY config /app/config

# Create data directories
RUN mkdir -p /app/storage_root /app/data

# Non-root unprivileged container execution (SH-4, FR-025, SC-013)
RUN addgroup -S forma && adduser -S forma -G forma && chown -R forma:forma /app

EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
    CMD curl -f http://localhost:8080/api/v1/health || exit 1

USER forma

ENTRYPOINT ["/sbin/tini", "--"]
CMD ["/usr/local/bin/backend-engine"]
