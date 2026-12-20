# The server in a container. Takes the archives of a release from dist, so nothing is compiled here:
#   gh release download v0.1.1 --pattern '*linux*' --dir dist
#   docker build --build-arg VERSION=0.1.1 --tag recall .
FROM --platform=$BUILDPLATFORM debian:12-slim AS files
ARG VERSION
ARG TARGETARCH
COPY dist/recall-${VERSION}-linux-*.tar.gz /tmp/
RUN case "$TARGETARCH" in amd64) arch=x64 ;; *) arch=$TARGETARCH ;; esac \
  && mkdir -p /app /data \
  && tar -xzf "/tmp/recall-$VERSION-linux-$arch.tar.gz" -C /app --strip-components 1

# No shell and no package manager, only what the program needs to start.
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=files /app /app
COPY --from=files --chown=nonroot:nonroot /data /data
ENV RECALL_LISTEN=0.0.0.0:3000 PATH=/app:/usr/bin:/bin
EXPOSE 3000
VOLUME /data
# The server finishes its work on this signal.
STOPSIGNAL SIGINT
CMD ["/app/recall-server"]
