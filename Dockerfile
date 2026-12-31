# Runs the Obscura MCP server over stdio, using the prebuilt release binary
# so the image does not have to compile V8.
FROM debian:bookworm-slim

# Update both values together for each release.
ARG OBSCURA_VERSION=0.3.1
ARG OBSCURA_SHA256=cb0b83675c55526e9e560416c52727e2c5d42bb3056bebd60bc3a49d1dea483a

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
