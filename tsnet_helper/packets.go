package main

import (
	"fmt"
	"net"
	"net/netip"
)

// A single game session owns one packet socket. The session id keeps late
// datagrams or a delayed close from affecting a replacement session.
type gameSocket struct {
	id   uint64
	conn net.PacketConn
}

type packetEvent struct {
	Event   string `json:"event"`
	Session uint64 `json:"session"`
	Addr    string `json:"addr,omitempty"`
	Data    []byte `json:"data,omitempty"`
	Message string `json:"message,omitempty"`
}

func (s *gameSocket) close() {
	if s.conn != nil {
		s.conn.Close()
		s.conn = nil
	}
}

func (s *gameSocket) bind(id uint64, conn net.PacketConn, send func(packetEvent)) {
	s.close()
	s.id, s.conn = id, conn
	send(packetEvent{Event: "bound", Session: id, Addr: conn.LocalAddr().String()})
	go func() {
		buf := make([]byte, 65535)
		for {
			n, from, err := conn.ReadFrom(buf)
			if err != nil {
				send(packetEvent{Event: "ended", Session: id, Message: err.Error()})
				return
			}
			send(packetEvent{Event: "packet", Session: id, Addr: from.String(), Data: buf[:n]})
		}
	}()
}

func (s *gameSocket) write(m cmdMsg) error {
	if s.conn == nil || s.id != m.Session {
		return nil
	}
	addr, err := netip.ParseAddrPort(m.Addr)
	if err != nil || !addr.Addr().Is4() || addr.Port() == 0 {
		return fmt.Errorf("invalid game address")
	}
	_, err = s.conn.WriteTo(m.Data, net.UDPAddrFromAddrPort(addr))
	return err
}
