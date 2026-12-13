# The agent's browser (specs/010, ADR 0013; specs/049, ADR 0050):
# Chromium, headed on a virtual display of its own (Xvfb), driven by the
# gateway over CDP, online only through the gateway's egress proxy.
#
#   docker build -f deploy/browser.Dockerfile -t sesh-browser:dev .
#
# The container is untrusted: it holds no secrets (the gateway fills
# logins), and its only network reaches the gateway.
FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e

# Behind a proxy (scripts/dev-images.sh), apt goes over HTTPS with the
# proxy's CA, for this step only; CI passes none and nothing changes.
RUN --mount=type=secret,id=proxy_ca,required=false,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
      sed -i 's|http://deb.debian.org|https://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources; \
      echo 'Acquire::https::CAInfo "/run/secrets/proxy_ca";' > /etc/apt/apt.conf.d/99-proxy-ca; \
    fi; \
    apt-get update \
 && apt-get install -y --no-install-recommends chromium xvfb socat fonts-liberation fonts-noto-color-emoji ca-certificates \
 && rm -rf /var/lib/apt/lists/* /etc/apt/apt.conf.d/99-proxy-ca \
 && sed -i 's|https://deb.debian.org|http://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources \
 && useradd --uid 10001 --create-home --home-dir /home/browser browser \
 && mkdir /profile && chown 10001:10001 /profile

COPY deploy/browser/start.sh /usr/local/bin/sesh-browser-start
COPY deploy/browser/display.sh /usr/local/bin/sesh-browser-display
RUN chmod 0755 /usr/local/bin/sesh-browser-start /usr/local/bin/sesh-browser-display

# A new profile volume copies /profile's owner, so Chromium can write it.
USER 10001:10001
# CDP, on the container's own address (its only network is the gateway's).
EXPOSE 9222
ENTRYPOINT ["/usr/local/bin/sesh-browser-start"]
