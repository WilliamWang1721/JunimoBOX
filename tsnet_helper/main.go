// Optional embedded userspace Tailscale sidecar for JunimoBox Co-op.
// Uses Tailscale's official BSD-3-Clause `tailscale.com/tsnet` library:
// zero root privileges, zero TUN driver / Network Extension required.
//
// Build (optional):
//
//	cd tsnet_helper && go build -mod=readonly -trimpath -ldflags="-s -w" -o ../dist/junimobox-tsnet .
package main

import (
	"bufio"
	"context"
	"encoding/json"
	"flag"
	"fmt"
	"net"
	"os"
	"strings"
	"sync"
	"time"

	"tailscale.com/tsnet"
)

type cmdMsg struct {
	Cmd     string `json:"cmd"`
	Session uint64 `json:"session"`
	Addr    string `json:"addr"`
	Data    []byte `json:"data"`
}

type peerInfo struct {
	Hostname string `json:"hostname"`
	DNSName  string `json:"dns_name"`
	IPv4     string `json:"ipv4"`
	OS       string `json:"os"`
	Online   bool   `json:"online"`
}

var emitMu sync.Mutex

func emit(v any) {
	b, _ := json.Marshal(v)
	emitMu.Lock()
	fmt.Println(string(b))
	emitMu.Unlock()
}

func main() {
	stateDir := flag.String("state-dir", "", "tsnet state directory")
	hostname := flag.String("hostname", "junimobox", "tailnet hostname")
	flag.Parse()

	srv := &tsnet.Server{
		Hostname: *hostname,
		Dir:      *stateDir,
		Logf:     func(string, ...any) {},
	}
	defer srv.Close()

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	var loginCancel context.CancelFunc
	defer func() {
		if loginCancel != nil {
			loginCancel()
		}
	}()

	emitStatus := func() {
		lc, err := srv.LocalClient()
		if err != nil {
			emit(map[string]any{"event": "error", "message": err.Error()})
			return
		}
		st, err := lc.Status(ctx)
		if err != nil {
			emit(map[string]any{"event": "error", "message": err.Error()})
			return
		}
		selfIP := ""
		selfHost := ""
		if st.Self != nil {
			selfHost = st.Self.HostName
			for _, ip := range st.Self.TailscaleIPs {
				if ip.Is4() {
					selfIP = ip.String()
					break
				}
			}
		}
		peers := make([]peerInfo, 0, len(st.Peer))
		for _, p := range st.Peer {
			ipv4 := ""
			for _, ip := range p.TailscaleIPs {
				if ip.Is4() {
					ipv4 = ip.String()
					break
				}
			}
			if ipv4 == "" {
				continue
			}
			peers = append(peers, peerInfo{
				Hostname: p.HostName,
				DNSName:  strings.TrimSuffix(p.DNSName, "."),
				IPv4:     ipv4,
				OS:       p.OS,
				Online:   p.Online,
			})
		}
		emit(map[string]any{
			"event":    "status",
			"state":    st.BackendState,
			"ip":       selfIP,
			"hostname": selfHost,
			"tailnet":  st.MagicDNSSuffix,
			"peers":    peers,
		})
	}

	var game gameSocket
	defer game.close()
	scanner := bufio.NewScanner(os.Stdin)
	scanner.Buffer(make([]byte, 4096), 128*1024)
	for scanner.Scan() {
		var m cmdMsg
		if err := json.Unmarshal(scanner.Bytes(), &m); err != nil {
			continue
		}
		switch m.Cmd {
		case "bind":
			ip, _ := srv.TailscaleIPs()
			if !ip.Is4() || ip.String() != m.Addr {
				emit(packetEvent{Event: "ended", Session: m.Session, Message: "Tailscale address changed; refresh status"})
				continue
			}
			conn, err := srv.ListenPacket("udp4", net.JoinHostPort(ip.String(), "0"))
			if err != nil {
				emit(packetEvent{Event: "ended", Session: m.Session, Message: err.Error()})
				continue
			}
			game.bind(m.Session, conn, func(ev packetEvent) { emit(ev) })
		case "packet":
			if err := game.write(m); err != nil {
				emit(map[string]any{"event": "error", "message": err.Error()})
			}
		case "unbind":
			if m.Session == game.id {
				game.close()
			}
		case "status":
			if err := srv.Start(); err != nil {
				emit(map[string]any{"event": "error", "message": err.Error()})
				continue
			}
			emitStatus()
		case "login":
			if err := srv.Start(); err != nil {
				emit(map[string]any{"event": "error", "message": err.Error()})
				continue
			}
			if loginCancel != nil {
				loginCancel()
			}
			var lctx context.Context
			lctx, loginCancel = context.WithCancel(ctx)
			go func(lctx context.Context) {
				lc, err := srv.LocalClient()
				if err != nil {
					emit(map[string]any{"event": "error", "message": err.Error()})
					return
				}
				_ = lc.StartLoginInteractive(lctx)
				for i := 0; i < 60; i++ {
					st, err := lc.Status(lctx)
					if err == nil {
						if st.AuthURL != "" {
							emit(map[string]any{"event": "auth_url", "url": st.AuthURL})
							break
						}
						if st.BackendState == "Running" {
							emitStatus()
							return
						}
					}
					select {
					case <-lctx.Done():
						return
					case <-time.After(500 * time.Millisecond):
					}
				}
			}(lctx)
		case "logout":
			game.close()
			if lc, err := srv.LocalClient(); err == nil {
				_ = lc.Logout(ctx)
			}
			emitStatus()
		case "quit":
			return
		}
	}
}
