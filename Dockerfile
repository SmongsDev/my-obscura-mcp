# Runs the Obscura MCP server over stdio, using the prebuilt release binary
# so the image does not have to compile V8.
FROM debian:bookworm-slim

# Update both values together for each release.
ARG OBSCURA_VERSION=0.4.0
ARG OBSCURA_SHA256=a6ec3bca27bf0a43ba4b80282719fd9ebf1fe81e7a03f61150fd8e43d00a429e

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && curl -fsSL -o /tmp/obscura.tar.gz \
        "https://github.com/SmongsDev/my-obscura-mcp/releases/download/v${OBSCURA_VERSION}/obscura-x86_64-unknown-linux-gnu.tar.gz" \
    && echo "${OBSCURA_SHA256}  /tmp/obscura.tar.gz" | sha256sum -c - \
    && tar xzf /tmp/obscura.tar.gz -C /usr/local/bin obscura \
    && rm /tmp/obscura.tar.gz \
    && apt-get purge -y --auto-remove curl \
    && rm -rf /var/lib/apt/lists/*

RUN useradd --create-home obscura
USER obscura

ENTRYPOINT ["obscura", "mcp"]
