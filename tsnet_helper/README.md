# Optional tsnet sidecar

From this directory, use a Go toolchain matching `go.mod`:

```sh
go mod verify
go test -mod=readonly ./...
CGO_ENABLED=0 go build -mod=readonly -trimpath -o ../dist/junimobox-tsnet .
```

The lock files are maintained with `go mod tidy`; ordinary package builds
must not change them. The development sidecar handles login and status and carries game datagrams through a session-specific tsnet packet socket.
Production packages leave it out by default so it does not shadow the system
Tailscale backend. For isolated development Linux/macOS packages only, use
`INCLUDE_EXPERIMENTAL_TSNET=1`. A build or `-help` smoke test does not establish that two clients can pass
co-op traffic. Verify the supported system-Tailscale game path on two
authorized clients separately before describing a release as end-to-end
tested.
